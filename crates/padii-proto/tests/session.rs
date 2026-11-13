//! The session, the clients' tokens and the safe retries (design §8.2,
//! `padii_proto::session`): a pad and its hosts, with real frames.

use padii_proto::error::Code;
use padii_proto::frame::{Header, MAX_FRAME_LEN};
use padii_proto::session::{Admit, Collect, ReplyCache, Seq, Session};
use padii_proto::*;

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
        let reply = match admit {
            Admit::Run => {
                let Request::SetProfile(SetProfile { slot, .. }) = req else { panic!() };
                self.profile = slot;
                self.runs += 1;
                Reply::Done { to: envelope::id::SET_PROFILE, done: Done::default() }
            }
            // Not done again: the reply is the error.
            Admit::Evicted => Reply::Error(Error::new(Code::ReplyEvicted)),
            _ => return Ok(admit),
        };
        let mut buf = [0u8; MAX_FRAME_LEN];
        let rh = self.session.cache.reply_header().unwrap();
        let n = reply.to_frame(rh, &mut buf).unwrap();
        self.session.cache.finish(&buf[..n]).unwrap();
        Ok(admit)
    }

    /// Collect (EP0 IN) by seq: the frame the pad sends; `Err` is the
    /// error the pad sends with no request's header (103).
    fn collect(&self, seq: u16) -> Result<Vec<u8>, Code> {
        let mut buf = [0u8; MAX_FRAME_LEN];
        match self.session.cache.collect(seq) {
            Collect::Reply(f) => Ok(f.to_vec()),
            Collect::Pending { token } => Ok(Header::pending(token, seq).to_bytes().to_vec()),
            Collect::Evicted { token } => {
                let n =
                    Reply::Error(Error::new(Code::ReplyEvicted)).to_frame(Header::reply(token, seq), &mut buf).unwrap();
                Ok(buf[..n].to_vec())
            }
            Collect::Unknown => Err(Code::UnknownSeq),
        }
    }
}

/// What a host makes of a collect.
#[derive(PartialEq, Eq, Debug)]
enum Got {
    /// Its reply: `Done` or the error code.
    Done,
    Error(u16),
    /// No reply for it: `103`, or another token's frame.
    NotMine,
}

/// A host's collect: the frame only when it answers `request`.
fn host_collect(pad: &Pad, request: Header) -> Got {
    let Ok(f) = pad.collect(request.seq) else { return Got::NotMine };
    let (h, _) = frame::split(&f).unwrap();
    if !h.answers(&request) {
        return Got::NotMine;
    }
    match decode_reply_frame(&f).unwrap() {
        Incoming::Reply(_, Reply::Error(e)) => Got::Error(e.code),
        Incoming::Reply(..) => Got::Done,
        Incoming::Pending(_) => panic!("the test pad works at once"),
    }
}

fn set_profile(slot: u8) -> Request<'static> {
    Request::SetProfile(SetProfile { slot, persist: false, confirm: None })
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
    let mut c: ReplyCache = ReplyCache::new();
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
    let mut c: ReplyCache = ReplyCache::new();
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
    assert_eq!(host_collect(&pad, Header::request(a, 1)), Got::Done);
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
    assert_eq!(host_collect(&pad, Header::request(b, 1)), Got::Done);
    assert_eq!(host_collect(&pad, Header::request(a, 1)), Got::NotMine);

    // Only the same client's same bytes are a retry.
    assert_eq!(pad.submit(&fb), Ok(Admit::Replay));
    assert_eq!(pad.runs, 2);
}

/// The TUI submits, the CLI submits and collects, then the TUI collects:
/// its reply is still there.
#[test]
fn a_second_program_does_not_push_out_the_first_ones_reply() {
    let mut pad = Pad::new();
    let tui = pad.hello();
    let cli = pad.hello();
    assert_eq!(pad.submit(&frame(tui, 100, set_profile(1))), Ok(Admit::Run));
    assert_eq!(pad.submit(&frame(cli, 7000, set_profile(5))), Ok(Admit::Run));
    assert_eq!(host_collect(&pad, Header::request(cli, 7000)), Got::Done);
    assert_eq!(host_collect(&pad, Header::request(tui, 100)), Got::Done);
    // And the TUI's retry is still a retry.
    assert_eq!(pad.submit(&frame(tui, 100, set_profile(1))), Ok(Admit::Replay));
    assert_eq!(pad.runs, 2);
}

/// The TUI and the CLI at once, with the same seq by chance: neither
/// takes the other's reply, and a submit again gets each its own.
#[test]
fn two_programs_never_collect_each_others_replies() {
    let mut pad = Pad::new();
    let tui = pad.hello();
    let cli = pad.hello();
    let t_req = Header::request(tui, 40);
    let c_req = Header::request(cli, 40);
    let t_frame = frame(tui, 40, set_profile(1));

    assert_eq!(pad.submit(&t_frame), Ok(Admit::Run));
    assert_eq!(pad.submit(&frame(cli, 40, set_profile(5))), Ok(Admit::Run));
    // A Collect for seq 40 gets the most recent: the CLI's. The TUI does
    // not take it.
    assert_eq!(host_collect(&pad, t_req), Got::NotMine);
    assert_eq!(host_collect(&pad, c_req), Got::Done);
    // The TUI submits again: a retry (not run again), and now its reply
    // is the most recent.
    assert_eq!(pad.submit(&t_frame), Ok(Admit::Replay));
    assert_eq!(pad.runs, 2);
    assert_eq!(host_collect(&pad, t_req), Got::Done);
    assert_eq!(host_collect(&pad, c_req), Got::NotMine);

    // With identical bytes too: the TUI's frame differs by its token.
    assert_eq!(pad.submit(&frame(tui, 41, set_profile(5))), Ok(Admit::Run));
    assert_eq!(pad.submit(&frame(cli, 41, set_profile(5))), Ok(Admit::Run));
    assert_eq!(host_collect(&pad, Header::request(tui, 41)), Got::NotMine);
    assert_eq!(host_collect(&pad, Header::request(cli, 41)), Got::Done);
}

/// A third client: the least recently used reply is replaced. Its
/// collect gets 306, not 103, and its retry is not done again.
#[test]
fn a_third_client_replaces_the_least_recently_used_reply() {
    let mut pad = Pad::new();
    let clients: Vec<u32> = (0..3).map(|_| pad.hello()).collect();
    // Clients 0 and 1 submit; client 0 then uses its entry again (a
    // retry), so client 1's is the least recently used.
    for (i, &t) in clients[..2].iter().enumerate() {
        assert_eq!(pad.submit(&frame(t, 10 + i as u16, set_profile(i as u8))), Ok(Admit::Run));
    }
    assert_eq!(pad.submit(&frame(clients[0], 10, set_profile(0))), Ok(Admit::Replay));
    assert_eq!(pad.submit(&frame(clients[2], 12, set_profile(2))), Ok(Admit::Run));
    assert_eq!(pad.runs, 3);

    // Client 1's reply was replaced: 306, with its token and seq.
    let one = Header::request(clients[1], 11);
    assert_eq!(host_collect(&pad, one), Got::Error(Code::ReplyEvicted as u16));
    // The others keep theirs.
    for (i, &t) in clients.iter().enumerate().filter(|(i, _)| *i != 1) {
        assert_eq!(host_collect(&pad, Header::request(t, 10 + i as u16)), Got::Done, "client {i}");
    }
    // A seq never sent is still 103.
    assert_eq!(pad.collect(999), Err(Code::UnknownSeq));

    // Client 1 sends the request again: not done again, 306 again.
    assert_eq!(pad.submit(&frame(clients[1], 11, set_profile(1))), Ok(Admit::Evicted));
    assert_eq!(pad.runs, 3);
    assert_eq!(host_collect(&pad, one), Got::Error(Code::ReplyEvicted as u16));
    // Its next request (a new seq) runs.
    assert_eq!(pad.submit(&frame(clients[1], 13, set_profile(1))), Ok(Admit::Run));
    assert_eq!(host_collect(&pad, Header::request(clients[1], 13)), Got::Done);
}

/// A slot with a request in work is never replaced: a new client is busy
/// until the work is done, even when that slot is the least recently
/// used.
#[test]
fn a_slot_with_a_request_in_work_is_never_replaced() {
    let mut c: ReplyCache = ReplyCache::new();
    let req = |t: u32, s: u16| (Header::request(t, s), frame(t, s, set_profile(0)));
    // B is done.
    let (hb, fb) = req(2, 2);
    assert_eq!(c.admit(&hb, &fb), Admit::Run);
    c.finish(&Header::reply(2, 2).to_bytes()).unwrap();
    // A's request is in work; B retries (a replay needs no work), so A's
    // slot is the least recently used.
    let (ha, fa) = req(1, 1);
    assert_eq!(c.admit(&ha, &fa), Admit::Run);
    assert_eq!(c.admit(&hb, &fb), Admit::Replay);
    // E: busy, and A's request stays.
    let (he, fe) = req(5, 5);
    assert_eq!(c.admit(&he, &fe), Admit::Busy);
    assert_eq!(c.collect(1), Collect::Pending { token: 1 });
    assert_eq!(c.reply_header(), Some(Header::reply(1, 1)));
    c.finish(&Header::reply(1, 1).to_bytes()).unwrap();
    assert_eq!(c.collect(1), Collect::Reply(&Header::reply(1, 1).to_bytes()));
    // Then E gets the least recently used slot: B's (A's was just used).
    assert_eq!(c.admit(&he, &fe), Admit::Run);
    assert_eq!(c.collect(1), Collect::Reply(&Header::reply(1, 1).to_bytes()));
    assert_eq!(c.collect(2), Collect::Evicted { token: 2 });

    // With one slot: the client in work holds it, E is busy.
    let mut one: ReplyCache<1> = ReplyCache::new();
    assert_eq!(one.admit(&ha, &fa), Admit::Run);
    assert_eq!(one.admit(&he, &fe), Admit::Busy);
    assert_eq!(one.collect(1), Collect::Pending { token: 1 });
    one.finish(&Header::reply(1, 1).to_bytes()).unwrap();
    assert_eq!(one.admit(&he, &fe), Admit::Run);
    assert_eq!(one.collect(1), Collect::Evicted { token: 1 });
}

/// The markers are one per client and at most `EVICTED`: the oldest goes,
/// and its collect is then 103.
#[test]
fn the_oldest_eviction_marker_goes_first() {
    use padii_proto::session::{CLIENTS, EVICTED};
    let mut c: ReplyCache = ReplyCache::new();
    let n = CLIENTS + EVICTED + 1;
    for t in 1..=n as u32 {
        let h = Header::request(t, t as u16);
        assert_eq!(c.admit(&h, &frame(t, t as u16, set_profile(0))), Admit::Run);
        c.finish(&Header::reply(t, t as u16).to_bytes()).unwrap();
    }
    // 1 was evicted first and its marker is gone; the next EVICTED have
    // one.
    assert_eq!(c.collect(1), Collect::Unknown);
    for t in 2..=(EVICTED as u32 + 1) {
        assert_eq!(c.collect(t as u16), Collect::Evicted { token: t }, "{t}");
    }
    for t in (EVICTED as u32 + 2)..=n as u32 {
        assert!(matches!(c.collect(t as u16), Collect::Reply(_)), "{t}");
    }
    // A bus reset forgets them.
    c.clear();
    assert_eq!(c.collect(2), Collect::Unknown);
}

/// The RAM the firmware reserves for the reply cache of 2 slots.
#[test]
fn the_reply_cache_size() {
    use padii_proto::session::{CLIENTS, EVICTED, REPLY_CACHE_BYTES};
    assert_eq!((CLIENTS, EVICTED), (2, 4));
    // 2 slots of 532 bytes (512 for the reply, 20 for its key, state and
    // use stamp), 4 markers of 8 bytes, the clock and the ring index.
    assert_eq!(REPLY_CACHE_BYTES, 2 * 532 + 4 * 8 + 4 + 4);
    assert_eq!(REPLY_CACHE_BYTES, 1104);
    assert_eq!(std::mem::size_of::<Session>(), REPLY_CACHE_BYTES + 8);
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
