//! The control channel's state machine (M2 part C, design §8.10): the
//! firmware's USB side (`front.rs`) and core 1's work (`channel/`),
//! with a fake USB (setup packets and data on EP0, frames on the vendor
//! interface) and pad-store's mock flash in place of core 0.
//!
//! Every message, the retries, the eviction, `Busy`, a transaction whose
//! CRC fails (nothing changes), a stale `Begin` (`301`), a newer config
//! (`302`), and a host's `SetProfile` over unsaved changes (`307`).

#[path = "../../../crates/pad-store/tests/common/mod.rs"]
mod mock;

use core::cell::RefCell;
use mock::{MockFlash, block_on};
use pad_config::*;
use pad_proto::ep0::{Ep0Op, Setup};
use pad_proto::frame::{Assembled, Header, MAX_FRAME_LEN, Packets, Reassembler};
use pad_proto::msg::*;
use pad_proto::{Code, Error, Reply, Request, SectionReader, decode_reply_frame};
use pad_rp_host_tests::board::{BOARD, MODEL, keys};
use pad_rp_host_tests::channel::{self, Actions, After, Env, FrontLock, OUT_LEN, RawEdge, Service, Storage, Watch};
use pad_rp_host_tests::config::{self, Config};
use pad_rp_host_tests::front::{Cbor, EVENT_BYTES, Front, Now};
use pad_rp_host_tests::layer::{Banner, MESSAGE_MS, Message, Pc};
use pad_rp_host_tests::mode::Mode;
use pad_rp_host_tests::zen::{self, Calm, DISPLAY_OFF, DISPLAY_ON, Panel};
use pad_store::{RP2040_REGION, Store};

/// The store, and how many loads core 1 asked for (on the pad, each is a
/// hand-off to core 0, and a key the store lacks is a scan of the map).
struct Flash<'a>(Store<&'a mut MockFlash>, u32);

impl Storage for Flash<'_> {
    async fn load(&mut self, key: pad_store::Key, out: &mut [u8]) -> Result<Option<usize>, pad_store::Error> {
        self.1 += 1;
        self.0.load(key, out).await
    }
    async fn save(&mut self, key: pad_store::Key, bytes: &[u8]) -> Result<(), pad_store::Error> {
        self.0.store(key, bytes).await
    }
    async fn remove(&mut self, key: pad_store::Key) -> Result<(), pad_store::Error> {
        self.0.remove(key).await
    }
    async fn format(&mut self) -> Result<(), pad_store::Error> {
        self.0.format().await
    }
}

struct Lock(RefCell<Front>);

impl FrontLock for Lock {
    fn with<R>(&self, f: impl FnOnce(&mut Front) -> R) -> R {
        f(&mut self.0.borrow_mut())
    }
}

const ENV: Env = Env { board: &BOARD, model: &MODEL, running: Mode::XInput, vendor: true };
const NOW: Now = Now { uptime_ms: 1234, pins: 0, buttons: 0, dpad: 0 };

struct Pad<'a> {
    front: Lock,
    svc: Service,
    cfg: Config,
    flash: Flash<'a>,
    /// What the last request asked the firmware to do after its reply.
    after: After,
    runtime_posts: u32,
    /// The banners the requests asked for (2026-10-27), in order.
    pcs: Vec<Pc>,
}

fn put_section<R: Record>(store: &mut Store<&mut MockFlash>, id: SectionId, rec: &R) {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(rec, &mut buf).unwrap();
    block_on(store.store(config::key(id).unwrap(), &buf[..n])).unwrap();
}

impl<'a> Pad<'a> {
    fn boot(flash: &'a mut MockFlash) -> Self {
        let (mut store, _) = block_on(Store::open(flash, RP2040_REGION)).unwrap();
        let cfg = block_on(config::boot(&mut store, &MODEL, None)).config;
        let mut flash = Flash(store, 0);
        let mut svc = Service::new(0xC0FFEE);
        block_on(svc.boot(&mut flash, &ENV));
        let front = Lock(RefCell::new(Front::new()));
        let hello = {
            let mut b = [0u8; MAX_FRAME_LEN];
            let info = channel::HelloInfo { build_id: "test+", board_uid: [1, 2, 3, 4, 5, 6, 7, 8] };
            let n = channel::hello_message(&ENV, &info, &mut b).unwrap();
            b[..n].to_vec()
        };
        assert!(front.with(|f| f.publish_hello(&hello)));
        front.with(|f| f.set_keys(MODEL.keys.iter().map(|k| (k.gpio, k.id.0))));
        let mut pad = Self { front, svc, cfg, flash, after: After::Nothing, runtime_posts: 0, pcs: Vec::new() };
        pad.publish();
        pad
    }

    fn publish(&mut self) {
        channel::publish(&self.front, &mut self.svc, &self.cfg, &ENV, false);
    }

    /// An EP0 IN request: the reply, or `None` for a stall.
    fn ep0_in(&mut self, op: Ep0Op) -> Option<Vec<u8>> {
        let mut buf = [0u8; 512];
        let n = self.front.with(|f| f.control_in(&op.setup(512), &NOW, || 0x5EED_0001, &mut buf))?;
        Some(buf[..n].to_vec())
    }

    /// EP0 Submit: taken, or stalled.
    fn submit(&mut self, frame: &[u8]) -> bool {
        let setup = Ep0Op::Submit.setup(frame.len() as u16);
        self.front.with(|f| f.control_out(&setup, frame)).unwrap()
    }

    /// Core 1 serves the requests that wait.
    fn step(&mut self) {
        let mut out = [0u8; OUT_LEN];
        while let Some(s) = block_on(channel::serve(
            &self.front,
            &mut self.svc,
            &mut self.cfg,
            &ENV,
            &mut self.flash,
            &NOW,
            || 0x5EED_0002,
            &mut out,
        )) {
            if s.handled.runtime {
                self.runtime_posts += 1;
            }
            self.after = s.handled.after;
            self.pcs.extend(s.handled.pc);
        }
        self.publish();
    }

    fn collect(&mut self, seq: u16) -> Vec<u8> {
        self.ep0_in(Ep0Op::Collect { seq }).unwrap()
    }

    fn hello(&mut self) -> u32 {
        let f = self.ep0_in(Ep0Op::Hello(Hello { nonce: 0x0102 })).unwrap();
        match decode_reply_frame(&f).unwrap() {
            pad_proto::Incoming::Reply(_, Reply::Hello(h)) => {
                assert_eq!(h.nonce, 0x0102);
                h.token
            }
            other => panic!("{other:?}"),
        }
    }

    /// Submit, serve, collect: the reply frame.
    fn request(&mut self, token: u32, seq: u16, req: &Request<'_>) -> Vec<u8> {
        let mut b = [0u8; MAX_FRAME_LEN];
        let n = req.to_frame(Header::request(token, seq), &mut b).unwrap();
        assert!(self.submit(&b[..n]), "submit stalled");
        // Before core 1 took it: Pending.
        assert!(header(&self.collect(seq)).is_pending());
        self.step();
        let f = self.collect(seq);
        let h = header(&f);
        assert!(h.is_reply() && h.token == token && h.seq == seq, "{h:?}");
        f
    }

    fn done(&mut self, token: u32, seq: u16, req: &Request<'_>) -> Done {
        let f = self.request(token, seq, req);
        match decode_reply_frame(&f).unwrap() {
            pad_proto::Incoming::Reply(_, Reply::Done { to, done }) if to == req.id() => done,
            other => panic!("{req:?}: {other:?}"),
        }
    }

    fn error(&mut self, token: u32, seq: u16, req: &Request<'_>) -> Error {
        let f = self.request(token, seq, req);
        error_of(&f)
    }

    fn status(&mut self) -> StatusReply {
        match reply(&self.ep0_in(Ep0Op::Status).unwrap()) {
            Reply::Status(s) => s,
            other => panic!("{other:?}"),
        }
    }

    fn profiles(&mut self) -> Vec<ProfileEntry> {
        match reply(&self.ep0_in(Ep0Op::ListProfiles(ListProfiles { first: 0 })).unwrap()) {
            Reply::ListProfiles(l) => l.entries.iter().cloned().collect(),
            other => panic!("{other:?}"),
        }
    }

    /// Reads a whole section with GetSection parts.
    fn section(&mut self, token: u32, seq: &mut u16, section: SectionRef) -> Vec<u8> {
        let mut buf = vec![0u8; 4096];
        let mut r = SectionReader::new(section, &mut buf);
        while let Some(g) = r.next() {
            *seq += 1;
            let f = self.request(token, *seq, &Request::GetSection(g));
            let Ok(pad_proto::Incoming::Reply(_, Reply::GetSection(d))) = decode_reply_frame(&f) else {
                panic!("{:?}", decode_reply_frame(&f))
            };
            r.push(&d).unwrap();
        }
        r.bytes().unwrap().to_vec()
    }

    /// Stages `parts` and applies them, with the right length and CRC
    /// (or `bad_crc`).
    fn transaction(&mut self, token: u32, seq: &mut u16, parts: &[(SectionRef, &[u8])], bad_crc: bool) -> Vec<u8> {
        *seq += 1;
        let generation = self.status().config_gen;
        self.done(token, *seq, &Request::Begin(Begin { expect_config_gen: generation }));
        let mut all = Vec::new();
        for (s, bytes) in parts {
            for p in Put::chunks(*s, bytes) {
                *seq += 1;
                let d = self.done(token, *seq, &Request::Put(p));
                all.extend_from_slice(p.bytes);
                assert_eq!(d.staged, Some(all.len() as u16));
            }
        }
        let crc = pad_proto::crc32(&all) ^ u32::from(bad_crc);
        *seq += 1;
        self.request(token, *seq, &Request::Apply(Apply { len: all.len() as u32, crc }))
    }
}

fn header(f: &[u8]) -> Header {
    Header::from_bytes(f[..8].try_into().unwrap())
}

fn reply(f: &[u8]) -> Reply<'_> {
    match decode_reply_frame(f).unwrap() {
        pad_proto::Incoming::Reply(_, r) => r,
        other => panic!("{other:?}"),
    }
}

fn error_of(f: &[u8]) -> Error {
    match reply(f) {
        Reply::Error(e) => e,
        other => panic!("not an error: {other:?}"),
    }
}

fn code(e: &Error) -> Code {
    e.code().unwrap()
}

fn record<R: Record>(rec: &R) -> Vec<u8> {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(rec, &mut buf).unwrap();
    buf[..n].to_vec()
}

fn profile_rec(socd: SocdCode) -> ProfileRecord {
    ProfileRecord { schema: Some(SCHEMA_VERSION), socd: Some(socd), ..ProfileRecord::default() }
}

fn meta_rec(name: &str) -> ProfileMetaRecord {
    ProfileMetaRecord { schema: Some(SCHEMA_VERSION), name: WireText::new(name), enabled: Some(true) }
}

// --- the direct reads -------------------------------------------------------

#[test]
fn hello_and_status_need_no_session_the_other_reads_do() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let s = pad.status();
    assert_eq!((s.mode, s.profile, s.uptime_ms), (Some(InputMode::XInput), 0, 1234));
    for op in [
        Ep0Op::ListProfiles(ListProfiles { first: 0 }),
        Ep0Op::Events(Events { since: 0 }),
        Ep0Op::InputState,
        Ep0Op::ListLedPresets(ListLedPresets { first: 0 }),
    ] {
        assert_eq!(code(&error_of(&pad.ep0_in(op).unwrap())), Code::NoSession, "{op:?}");
    }
    let token = pad.hello();
    assert_ne!(token, 0);
    // A second client: its own token; the first stays valid.
    let second = pad.hello();
    assert_ne!(second, token);
    let f = pad.ep0_in(Ep0Op::Hello(Hello { nonce: 7 })).unwrap();
    let Reply::Hello(h) = reply(&f) else { panic!() };
    assert_eq!((h.magic, h.major, h.board, h.model_id), (pad_proto::HELLO_MAGIC, 2, BOARD.id, MODEL.id));
    assert_eq!((h.build_id, h.board_uid, h.key_count), ("test+", [1, 2, 3, 4, 5, 6, 7, 8], MODEL.keys.len() as u8));
    assert_eq!(h.model_hash, pad_proto::model_hash(&BOARD, &MODEL));
    assert!(h.capabilities.has(Cap::VendorInterface) && h.capabilities.has(Cap::FactoryReset));
    assert!(!h.capabilities.has(Cap::RestartConfigIdentity));
    assert_eq!(h.staging_len, channel::STAGING_LEN as u16);
    assert_eq!(pad.profiles().len(), 1, "slot 0: the factory profile");
    // Not ours: no answer, the identity's handler or a stall.
    let other = Setup { request_type: 0xC0, request: 0x47, value: 0, index: 0x5001, length: 64 };
    assert_eq!(pad.front.with(|f| f.control_in(&other, &NOW, || 1, &mut [0; 512])), None);
}

/// The USB side writes its replies with its small CBOR writer: the same
/// bytes as minicbor's encoding of the message.
#[test]
fn the_direct_reads_are_minicbors_bytes() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    pad.hello();
    for _ in 0..3 {
        channel::push_event(&pad.front, 99, EventKind::ConfigChanged(0x1234_5678));
    }
    let now = Now { uptime_ms: u64::MAX / 3, pins: 1 << 6 | 1 << 16, buttons: 0x2001, dpad: 0b1010 };
    for op in [
        Ep0Op::Status,
        Ep0Op::InputState,
        Ep0Op::ListProfiles(ListProfiles { first: 0 }),
        Ep0Op::ListLedPresets(ListLedPresets { first: 0 }),
        Ep0Op::Events(Events { since: 0 }),
        Ep0Op::Events(Events { since: 2 }),
    ] {
        let mut buf = [0u8; 512];
        let n = pad.front.with(|f| f.control_in(&op.setup(512), &now, || 1, &mut buf)).unwrap();
        let f = &buf[..n];
        let r = reply(f);
        let mut again = [0u8; 512];
        let m = r.to_frame(header(f), &mut again).unwrap();
        assert_eq!(f, &again[..m], "{op:?}");
    }
    let Reply::InputState(s) = reply(&{
        let mut b = [0u8; 512];
        let n = pad.front.with(|f| f.control_in(&Ep0Op::InputState.setup(512), &now, || 1, &mut b)).unwrap();
        b[..n].to_vec()
    }) else {
        panic!()
    };
    // GPIO 6 is B1, GPIO 16 S1.
    let key = |gpio| MODEL.keys.iter().find(|k| k.gpio == gpio).unwrap().id.0;
    assert_eq!(s.keys, 1 << key(6) | 1 << key(16));
    assert_eq!((s.buttons, s.dpad, s.event_seq), (0x2001, 0b1010, 3));
    // The writer's integers, at every width.
    for v in [0u64, 23, 24, 255, 256, 65535, 65536, u32::MAX as u64, u32::MAX as u64 + 1, u64::MAX] {
        let mut out = [0u8; 512];
        let n = {
            let mut w = Cbor::frame(Header::event(), &mut out);
            w.uint(v);
            w.end()
        };
        let mut want = [0u8; 16];
        let mut c = minicbor::encode::write::Cursor::new(&mut want[..]);
        minicbor::encode(v, &mut c).unwrap();
        let m = c.position();
        assert_eq!(&out[8..n], &want[..m], "{v}");
    }
}

#[test]
fn the_longest_event_and_entry_fit() {
    let edge = InputEdge { key: 255, down: true, action: Some(KeyAction::ProfileNext), queued_us: Some(u16::MAX) };
    let e = Event { seq: u16::MAX, time_us: u32::MAX, kind: Some(EventKind::Input(edge)) };
    let mut b = [0u8; EVENT_BYTES];
    let longest_event = channel::encode_event(&e, &mut b).unwrap();
    assert!(longest_event <= EVENT_BYTES);
    let e = Event { seq: u16::MAX, time_us: u32::MAX, kind: Some(EventKind::ConfigChanged(u32::MAX)) };
    assert!(channel::encode_event(&e, &mut b).is_some());
    let name = WireText::new("0123456789abcdef");
    let p = ProfileEntry { slot: 15, name: name.clone().unwrap(), enabled: true, hash: u32::MAX };
    let mut c = [0u8; 64];
    let mut cur = minicbor::encode::write::Cursor::new(&mut c[..]);
    minicbor::encode(&p, &mut cur).unwrap();
    let longest = cur.position();
    assert!(longest <= pad_rp_host_tests::front::ENTRY_BYTES);
    // A full list and a full batch fit a frame.
    assert!(8 + 6 + 16 * longest <= MAX_FRAME_LEN);
    assert!(8 + 16 + 16 * longest_event <= MAX_FRAME_LEN);
}

// --- submit, collect, retries ----------------------------------------------

#[test]
fn the_model_data_in_parts() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let bytes = pad.section(t, &mut seq, SectionRef::Model);
    assert!(bytes.len() > CHUNK_LEN, "more than one part: {}", bytes.len());
    assert!(bytes.len() <= channel::MODEL_DATA_LEN);
    let mut want = [0u8; 4096];
    let mut c = minicbor::encode::write::Cursor::new(&mut want[..]);
    minicbor::encode(pad_proto::ModelView::new(&BOARD, &MODEL), &mut c).unwrap();
    let n = c.position();
    assert_eq!(bytes, want[..n]);
    assert_eq!(pad_proto::crc32(&bytes), pad_proto::model_hash(&BOARD, &MODEL));
    // Past the end.
    let e = pad.error(t, 99, &Request::GetSection(GetSection { section: SectionRef::Model, offset: 5000 }));
    assert_eq!(code(&e), Code::BadOffset);
    // The global and the active profile: their records.
    let g = pad.section(t, &mut seq, SectionRef::Global);
    assert_eq!(decode_section::<GlobalRecord>(&g).unwrap().resolve(&MODEL).unwrap(), pad.cfg.global);
    let p = pad.section(t, &mut seq, SectionRef::Profile(0));
    assert_eq!(decode_section::<ProfileRecord>(&p).unwrap(), pad.cfg.profile.to_record());
    let m = pad.section(t, &mut seq, SectionRef::ModelId);
    assert_eq!(decode_section::<ModelRecord>(&m).unwrap().model_id, WireText::new(MODEL.id));
    // Empty: total 0.
    assert!(pad.section(t, &mut seq, SectionRef::Profile(5)).is_empty());
    assert!(pad.section(t, &mut seq, SectionRef::GameSlot).is_empty());
    assert!(pad.section(t, &mut seq, SectionRef::LedPreset(3)).is_empty());
}

#[test]
fn a_retry_replays_the_reply_and_does_the_work_once() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let req = Request::SetProfileMeta(SetProfileMeta { slot: 0, name: WireText::new("Retry"), enabled: None });
    let mut b = [0u8; MAX_FRAME_LEN];
    let n = req.to_frame(Header::request(t, 10), &mut b).unwrap();
    assert!(pad.submit(&b[..n]));
    // The same frame again before core 1 took it: taken, nothing new.
    assert!(pad.submit(&b[..n]));
    pad.step();
    let first = pad.collect(10);
    let generation = pad.status().config_gen;
    // Again after the reply: the reply again, the work not done again.
    assert!(pad.submit(&b[..n]));
    pad.step();
    assert_eq!(pad.collect(10), first);
    assert_eq!(pad.status().config_gen, generation);
    assert_eq!(pad.cfg.meta.name.as_str(), "Retry");
    // Another request with that seq and token: a new one.
    let req = Request::SetProfileMeta(SetProfileMeta { slot: 0, name: WireText::new("Other"), enabled: None });
    let n = req.to_frame(Header::request(t, 10), &mut b).unwrap();
    assert!(pad.submit(&b[..n]));
    pad.step();
    assert_ne!(pad.collect(10), first);
    assert_eq!(pad.cfg.meta.name.as_str(), "Other");
    // A collect of a seq never sent.
    assert_eq!(code(&error_of(&pad.collect(999))), Code::UnknownSeq);
}

#[test]
fn busy_while_a_request_waits_and_the_header_checks() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut b = [0u8; MAX_FRAME_LEN];
    let n = Request::Revert(Revert {}).to_frame(Header::request(t, 1), &mut b).unwrap();
    assert!(pad.submit(&b[..n]));
    let m = Request::Revert(Revert {}).to_frame(Header::request(t, 2), &mut b[256..]).unwrap();
    assert!(!pad.submit(&b[256..256 + m]), "a second request while the first waits: stalled");
    assert_eq!(pad.status().last_result, Code::Busy as u16);
    pad.step();
    assert!(pad.submit(&b[256..256 + m]), "after it: taken");
    pad.step();
    // A bad token, seq 0, no session: stalled, and Status says why.
    let n = Request::Revert(Revert {}).to_frame(Header::request(t ^ 0x55, 3), &mut b).unwrap();
    assert!(!pad.submit(&b[..n]));
    assert_eq!(pad.status().last_result, Code::BadToken as u16);
    let n = Request::Revert(Revert {}).to_frame(Header::request(t, 0), &mut b).unwrap();
    assert!(!pad.submit(&b[..n]));
    assert_eq!(pad.status().last_result, Code::BadSeq as u16);
    assert!(!pad.submit(&[1, 2, 3]));
    assert_eq!(pad.status().last_result, Code::BadFrame as u16);
    // A body that does not decode: a cached error reply.
    let mut f = Header::request(t, 4).to_bytes().to_vec();
    f.extend_from_slice(&[0x82, 0x0A, 0x01]);
    assert!(pad.submit(&f));
    pad.step();
    assert_eq!(code(&error_of(&pad.collect(4))), Code::BadMessage);
    assert_eq!(pad.status().last_result, Code::BadMessage as u16);
    // A bus reset ends the session.
    pad.front.with(pad_rp_host_tests::front::Front::reset);
    assert!(!pad.submit(&b[..n]));
    assert_eq!(pad.status().last_result, Code::NoSession as u16);
}

#[test]
fn a_third_client_evicts_the_oldest_reply() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let (a, b, c) = (pad.hello(), pad.hello(), pad.hello());
    pad.done(a, 5, &Request::ClearGameSlot(ClearGameSlot {}));
    pad.done(b, 6, &Request::ClearGameSlot(ClearGameSlot {}));
    pad.done(c, 7, &Request::ClearGameSlot(ClearGameSlot {}));
    // Client a's reply is gone: its retry gets 306, the work not done.
    let generation = pad.status().config_gen;
    let e = pad.error(a, 5, &Request::SetProfileMeta(SetProfileMeta { slot: 0, name: None, enabled: Some(false) }));
    assert_eq!(code(&e), Code::ReplyEvicted);
    assert_eq!(pad.status().config_gen, generation);
}

// --- transactions -------------------------------------------------------------

#[test]
fn a_transaction_writes_another_slot_and_save_keeps_it() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::UpPriority));
    let m = record(&meta_rec("Tekken"));
    let gen_before = pad.status().config_gen;
    let profiles_gen = pad.status().profiles_gen;
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Profile(3), &p), (SectionRef::ProfileMeta(3), &m)], false);
    let Reply::Done { done, .. } = reply(&f) else { panic!("{:?}", reply(&f)) };
    let want = decode_section::<ProfileRecord>(&p).unwrap().resolve(Slot::Stored(3), &MODEL).unwrap();
    assert_eq!(
        done.hashes.unwrap().iter().cloned().collect::<Vec<_>>(),
        [SlotHash { slot: 3, hash: want.content_hash() }]
    );
    assert!(done.ignored.is_none());
    let s = pad.status();
    assert!(s.config_gen > gen_before && s.profiles_gen > profiles_gen);
    assert_ne!(s.flags & status_flags::UNSAVED, 0, "in RAM only");
    let list = pad.profiles();
    assert_eq!(list.len(), 2);
    assert_eq!(
        (list[1].slot, list[1].name.clone(), list[1].hash),
        (3, WireText::new("Tekken").unwrap(), want.content_hash())
    );
    // Read back: the resolved record.
    assert_eq!(
        decode_section::<ProfileRecord>(&pad.section(t, &mut seq, SectionRef::Profile(3))).unwrap(),
        want.to_record()
    );
    // A switch to it reads the overlay.
    seq += 1;
    pad.done(t, seq, &Request::SetProfile(SetProfile { slot: 3, persist: false, confirm: None }));
    assert_eq!((pad.cfg.slot, pad.cfg.profile.settings.socd), (3, pad_core::SocdMode::UpPriority));
    assert_eq!(pad.status().profile, 3);
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    assert_eq!(pad.status().flags & status_flags::UNSAVED, 0);
    // A new boot finds it.
    drop(pad);
    let mut pad = Pad::boot(&mut flash);
    pad.hello();
    let list = pad.profiles();
    assert_eq!(list.iter().map(|e| e.slot).collect::<Vec<_>>(), [0, 3]);
    assert_eq!(list[1].hash, want.content_hash());
}

#[test]
fn a_failed_apply_changes_nothing() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::LastWins));
    let before = (pad.status(), pad.profiles(), pad.cfg.profile.clone());
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Profile(0), &p), (SectionRef::Profile(4), &p)], true);
    assert_eq!(code(&error_of(&f)), Code::BadCrc);
    let after = (StatusReply { last_result: 0, ..pad.status() }, pad.profiles(), pad.cfg.profile.clone());
    assert_eq!(after, before);
    assert_eq!(pad.status().last_result, Code::BadCrc as u16);
    // The transaction ended: an Apply without Begin.
    seq += 1;
    assert_eq!(code(&pad.error(t, seq, &Request::Apply(Apply { len: 0, crc: 0 }))), Code::NoTransaction);
    // A section that does not validate (a key not on the model): the
    // good one with it is not applied either.
    let mut map = KeyMap::new();
    map.set(pad_boards::KeyId(99), KeyAction::None).unwrap();
    let bad = record(&ProfileRecord { map: Some(map), ..profile_rec(SocdCode::Neutral) });
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Profile(4), &p), (SectionRef::Profile(5), &bad)], false);
    let e = error_of(&f);
    assert_eq!((code(&e), e.path.clone()), (Code::KeyNotOnModel, WireText::new("profile[5].map[99]")));
    assert_eq!(pad.profiles(), before.1);
    // Bytes that do not decode.
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Global, &[0xFF, 0x00][..])], false);
    assert_eq!(code(&error_of(&f)), Code::BadRecord);
    // A Put out of place, the model data, a slot out of range.
    seq += 1;
    let g = pad.status().config_gen;
    pad.done(t, seq, &Request::Begin(Begin { expect_config_gen: g }));
    for (put, want) in [
        (Put { section: SectionRef::Profile(1), offset: 4, bytes: &[1] }, Code::BadOffset),
        (Put { section: SectionRef::Model, offset: 0, bytes: &[1] }, Code::BadSection),
        (Put { section: SectionRef::Profile(16), offset: 0, bytes: &[1] }, Code::BadSlot),
        (Put { section: SectionRef::ProfileMeta(1), offset: 0, bytes: &[0; 33] }, Code::BadLength),
    ] {
        seq += 1;
        assert_eq!(code(&pad.error(t, seq, &Request::Put(put))), want, "{put:?}");
    }
}

#[test]
fn begin_with_a_stale_config_gen_is_refused() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let g = pad.status().config_gen;
    pad.done(t, 1, &Request::SetProfileMeta(SetProfileMeta { slot: 0, name: WireText::new("x"), enabled: None }));
    assert_eq!(code(&pad.error(t, 2, &Request::Begin(Begin { expect_config_gen: g }))), Code::ConfigChanged);
    // A change between Begin and Apply: 301 at Apply.
    let g = pad.status().config_gen;
    pad.done(t, 3, &Request::Begin(Begin { expect_config_gen: g }));
    let p = record(&profile_rec(SocdCode::Neutral));
    pad.done(t, 4, &Request::Put(Put { section: SectionRef::Profile(2), offset: 0, bytes: &p }));
    pad.done(t, 5, &Request::SetProfileMeta(SetProfileMeta { slot: 0, name: WireText::new("y"), enabled: None }));
    let apply = Request::Apply(Apply { len: p.len() as u32, crc: pad_proto::crc32(&p) });
    assert_eq!(code(&pad.error(t, 6, &apply)), Code::ConfigChanged);
    assert_eq!(pad.profiles().len(), 1);
}

#[test]
fn presets_named_must_exist() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = record(&ProfileRecord { leds: Some(LedRef::Custom(2)), ..profile_rec(SocdCode::Neutral) });
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Profile(1), &p)], false);
    let e = error_of(&f);
    assert_eq!((code(&e), e.path.clone()), (Code::NoPreset, WireText::new("profile[1].leds")));
    // With the preset in the same transaction: fine.
    let preset =
        record(&LedPresetRecord { schema: Some(SCHEMA_VERSION), name: WireText::new("Fire"), ..Default::default() });
    let f = pad.transaction(t, &mut seq, &[(SectionRef::LedPreset(2), &preset), (SectionRef::Profile(1), &p)], false);
    assert!(matches!(reply(&f), Reply::Done { .. }), "{:?}", reply(&f));
    let Reply::ListLedPresets(l) = reply(&pad.ep0_in(Ep0Op::ListLedPresets(ListLedPresets { first: 0 })).unwrap())
    else {
        panic!()
    };
    let e = &l.entries.iter().next().unwrap();
    assert_eq!((e.slot, e.name.clone()), (2, WireText::new("Fire").unwrap()));
    let bytes = pad.section(t, &mut seq, SectionRef::LedPreset(2));
    assert_eq!(e.hash, pad_proto::crc32(&bytes));
    // In use: not cleared.
    seq += 1;
    let e = pad.error(t, seq, &Request::ClearLedPreset(ClearLedPreset { slot: 2 }));
    assert_eq!((code(&e), e.path.clone()), (Code::NoPreset, WireText::new("profile[1].leds")));
    seq += 1;
    pad.done(t, seq, &Request::ClearProfile(ClearProfile { slot: 1 }));
    seq += 1;
    pad.done(t, seq, &Request::ClearLedPreset(ClearLedPreset { slot: 2 }));
    assert!(pad.section(t, &mut seq, SectionRef::LedPreset(2)).is_empty());
}

#[test]
fn unknown_fields_are_listed_as_ignored() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    // A profile with fields 20..30 that this firmware does not know.
    let mut buf = [0u8; 64];
    let mut c = minicbor::encode::write::Cursor::new(&mut buf[..]);
    let mut e = minicbor::Encoder::new(&mut c);
    e.map(11).unwrap().u8(0).unwrap().u8(1).unwrap();
    for k in 20..30u8 {
        e.u8(k).unwrap().u8(1).unwrap();
    }
    let n = c.position();
    let b = buf[..n].to_vec();
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Profile(2), &b)], false);
    let Reply::Done { done, .. } = reply(&f) else { panic!("{:?}", reply(&f)) };
    assert_eq!(done.ignored.unwrap().len(), MAX_IGNORED);
    assert_eq!(done.ignored_more, Some(true));
}

// --- the confirmations ----------------------------------------------------------

#[test]
fn a_save_over_a_newer_record_needs_its_token() {
    let mut flash = MockFlash::new();
    {
        let (mut store, _) = block_on(Store::open(&mut flash, RP2040_REGION)).unwrap();
        put_section(&mut store, SectionId::Profile(0), &ProfileRecord { schema: Some(99), ..ProfileRecord::default() });
    }
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    assert_ne!(pad.status().flags & status_flags::NEWER_CONFIG, 0);
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::UpPriority));
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(0), &p)], false);
    seq += 1;
    let e = pad.error(t, seq, &Request::Save(Save { force: None }));
    assert_eq!(code(&e), Code::NewerConfig);
    let token = e.confirm_token.unwrap();
    seq += 1;
    assert_eq!(code(&pad.error(t, seq, &Request::Save(Save { force: Some(token ^ 1) }))), Code::NewerConfig);
    let token = pad.error(t, seq + 1, &Request::Save(Save { force: None })).confirm_token.unwrap();
    seq += 2;
    pad.done(t, seq, &Request::Save(Save { force: Some(token) }));
    assert_eq!(pad.status().flags & (status_flags::NEWER_CONFIG | status_flags::UNSAVED), 0);
}

#[test]
fn a_host_switch_over_unsaved_changes_needs_its_token() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::LastWins));
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(1), &p)], false);
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    // An unsaved change of the active profile (the system layer's, say).
    pad.cfg.edit_meta(|m| m.enabled = false);
    pad.publish();
    seq += 1;
    let e = pad.error(t, seq, &Request::SetProfile(SetProfile { slot: 1, persist: true, confirm: None }));
    assert_eq!(code(&e), Code::UnsavedChanges);
    assert_eq!(pad.cfg.slot, 0);
    seq += 1;
    let confirm = Some(e.confirm_token.unwrap());
    pad.done(t, seq, &Request::SetProfile(SetProfile { slot: 1, persist: true, confirm }));
    assert_eq!((pad.cfg.slot, pad.cfg.global.default_profile), (1, 1));
    assert!(pad.runtime_posts > 0);
    // Slot 0's change is gone.
    assert!(pad.profiles().iter().find(|e| e.slot == 0).unwrap().enabled);
    // An empty slot.
    seq += 1;
    let e = pad.error(t, seq, &Request::SetProfile(SetProfile { slot: 9, persist: false, confirm: None }));
    assert_eq!(code(&e), Code::BadSlot);
    // The active slot cannot be cleared.
    seq += 1;
    assert_eq!(code(&pad.error(t, seq, &Request::ClearProfile(ClearProfile { slot: 1 }))), Code::Invalid);
}

#[test]
fn factory_reset_needs_its_token() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::LastWins));
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(1), &p)], false);
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    seq += 1;
    let e = pad.error(t, seq, &Request::FactoryReset(FactoryReset { confirm_token: None }));
    assert_eq!(code(&e), Code::ConfirmNeeded);
    assert_eq!(pad.after, After::Nothing);
    seq += 1;
    let d = pad.done(t, seq, &Request::FactoryReset(FactoryReset { confirm_token: e.confirm_token }));
    assert_eq!(d.effect, Some(Effect::Reenumerates));
    assert_eq!(pad.after, After::Reboot);
    // The reply reached the host (it collected it): the restart may go.
    assert!(pad.front.with(|f| f.delivered()));
    drop(pad);
    let mut pad = Pad::boot(&mut flash);
    pad.hello();
    assert_eq!(pad.profiles().len(), 1);
}

// --- modes, restarts, the game slot -----------------------------------------------

#[test]
fn set_mode_and_restart() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let d = pad.done(t, 1, &Request::SetMode(SetMode { mode: Some(InputMode::Switch), one_boot: true }));
    assert_eq!(d.effect, Some(Effect::NeedsRestart));
    assert_eq!(pad.cfg.global.default_mode, InputMode::XInput, "one boot: not the default");
    assert_ne!(pad.status().flags & status_flags::RESTART_PENDING, 0);
    pad.done(t, 2, &Request::Restart(Restart { into: Some(RestartTarget::Pad) }));
    assert_eq!(pad.after, After::Restart(Mode::Switch));
    pad.done(t, 3, &Request::SetMode(SetMode { mode: Some(InputMode::Hid), one_boot: false }));
    assert_eq!(pad.cfg.global.default_mode, InputMode::Hid);
    pad.done(t, 4, &Request::Restart(Restart { into: Some(RestartTarget::Bootsel) }));
    assert_eq!(pad.after, After::Bootsel);
    let e = pad.error(t, 5, &Request::Restart(Restart { into: Some(RestartTarget::ConfigIdentity) }));
    assert_eq!(code(&e), Code::NotSupported);
    let e = pad.error(t, 6, &Request::SetMode(SetMode { mode: None, one_boot: false }));
    assert_eq!(code(&e), Code::UnknownCode);
}

#[test]
fn the_game_slot_runs_in_place_of_the_active_profile() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::FirstWins));
    let f = pad.transaction(t, &mut seq, &[(SectionRef::GameSlot, &p)], false);
    let Reply::Done { done, .. } = reply(&f) else { panic!() };
    assert!(done.game_hash.is_some());
    assert_ne!(pad.status().flags & status_flags::GAME_SLOT, 0);
    assert_eq!(pad.svc.runtime(&pad.cfg, &ENV).settings.socd, pad_core::SocdMode::FirstWins);
    assert_eq!(pad.status().flags & status_flags::UNSAVED, 0, "never saved");
    assert!(!pad.section(t, &mut seq, SectionRef::GameSlot).is_empty());
    seq += 1;
    pad.done(t, seq, &Request::ClearGameSlot(ClearGameSlot {}));
    assert_eq!(pad.status().flags & status_flags::GAME_SLOT, 0);
    assert_eq!(pad.svc.runtime(&pad.cfg, &ENV), pad.cfg.runtime(&MODEL, Mode::XInput));
}

#[test]
fn revert_drops_every_ram_change() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::FirstWins));
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(0), &p), (SectionRef::Profile(6), &p)], false);
    assert_eq!(pad.profiles().len(), 2);
    seq += 1;
    pad.done(t, seq, &Request::Revert(Revert {}));
    assert_eq!(pad.profiles().len(), 1);
    assert_eq!(pad.status().flags & status_flags::UNSAVED, 0);
    assert_eq!(pad.cfg.profile, factory_default(&MODEL));
}

fn preset_list(pad: &mut Pad) -> Vec<LedPresetEntry> {
    match reply(&pad.ep0_in(Ep0Op::ListLedPresets(ListLedPresets { first: 0 })).unwrap()) {
        Reply::ListLedPresets(l) => l.entries.iter().cloned().collect(),
        other => panic!("{other:?}"),
    }
}

/// Round 16b: `Revert` read the whole slot index again (67 loads, most of
/// keys the store lacks, each a scan of the map on the pad): padctl gave
/// up on the S16 after 10 s of Pending. It reads the globals and the
/// active slot (3 loads), and only the slots and presets the overlay
/// wrote; the index it leaves is the one a boot builds.
#[test]
fn revert_reads_only_what_it_must() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::FirstWins));
    let preset =
        record(&LedPresetRecord { schema: Some(SCHEMA_VERSION), name: WireText::new("Fire"), ..Default::default() });
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(2), &p), (SectionRef::LedPreset(4), &preset)], false);
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));

    // Nothing unsaved: the globals and the active slot only.
    pad.flash.1 = 0;
    seq += 1;
    pad.done(t, seq, &Request::Revert(Revert {}));
    assert_eq!(pad.flash.1, 3);

    // A RAM change to the globals, a cleared slot, a new slot and a new
    // preset in the overlay.
    pad.cfg.edit_global(|g| g.led_brightness = 30);
    seq += 1;
    pad.done(t, seq, &Request::ClearProfile(ClearProfile { slot: 2 }));
    let other =
        record(&LedPresetRecord { schema: Some(SCHEMA_VERSION), name: WireText::new("Ice"), ..Default::default() });
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(7), &p), (SectionRef::LedPreset(1), &other)], false);
    assert_eq!(pad.profiles().iter().map(|e| e.slot).collect::<Vec<_>>(), [0, 7]);
    assert_eq!(preset_list(&mut pad).iter().map(|e| e.slot).collect::<Vec<_>>(), [1, 4]);
    pad.flash.1 = 0;
    seq += 1;
    pad.done(t, seq, &Request::Revert(Revert {}));
    // 3, then slots 2 and 7 (meta and content each), then preset 1.
    assert_eq!(pad.flash.1, 3 + 2 * 2 + 1);
    assert_eq!(pad.status().flags & status_flags::UNSAVED, 0);
    assert_eq!(pad.pcs.last(), Some(&Pc::Reverted));
    let profiles = pad.profiles();
    let presets = preset_list(&mut pad);
    assert_eq!(profiles.iter().map(|e| e.slot).collect::<Vec<_>>(), [0, 2]);
    assert_eq!(presets.iter().map(|e| e.slot).collect::<Vec<_>>(), [4]);
    drop(pad);

    // The same index as a boot builds from the flash.
    let mut pad = Pad::boot(&mut flash);
    pad.hello();
    assert_eq!(pad.profiles(), profiles);
    assert_eq!(preset_list(&mut pad), presets);
}

/// Round 17: on a store worn like the S16's (the globals saved 1700
/// times), the boot's index (48 loads) and a revert read the flash only
/// for the keys the store has. A load of a key it lacks reads nothing
/// (on the pad each such load was a scan of the whole map, about 290 ms).
#[test]
fn the_boot_index_and_revert_read_only_stored_keys() {
    let mut flash = MockFlash::new();
    {
        let (mut store, _) = block_on(Store::open(&mut flash, RP2040_REGION)).unwrap();
        put_section(&mut store, SectionId::Profile(3), &profile_rec(SocdCode::FirstWins));
        put_section(&mut store, SectionId::ProfileMeta(3), &meta_rec("Three"));
        for b in 0..1700u32 {
            let g = GlobalRecord {
                schema: Some(SCHEMA_VERSION),
                led_brightness: Some((b % 100) as u8),
                ..GlobalRecord::default()
            };
            put_section(&mut store, SectionId::Global, &g);
        }
    }

    // The boot as `main` and core 1 run it.
    {
        let (store, _) = block_on(Store::open(&mut flash, RP2040_REGION)).unwrap();
        let mut store = Flash(store, 0);
        let r0 = store.0.flash().reads;
        block_on(config::boot(&mut store.0, &MODEL, None));
        let mut svc = Service::new(0xC0FFEE);
        block_on(svc.boot(&mut store, &ENV));
        let reads = store.0.flash().reads - r0;
        // 3 loads, then 48; of them only the globals and slot 3's content
        // and name are stored: one record each, a header and the data.
        assert_eq!(store.1, 48);
        assert!(reads <= 3 * 2, "{reads} flash reads for the boot");
    }

    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    assert_eq!(pad.profiles().iter().map(|e| e.slot).collect::<Vec<_>>(), [0, 3]);
    let r0 = pad.flash.0.flash().reads;
    pad.done(t, 1, &Request::Revert(Revert {}));
    // The globals, slot 0's name and content (not stored).
    let reads = pad.flash.0.flash().reads - r0;
    assert!(reads <= 2, "{reads} flash reads for a revert");
}

/// A storage that collects the request's seq on EP0 at each load: what
/// a host sees while core 1 works on it.
struct Watching<'a, 'f> {
    flash: &'a mut Flash<'f>,
    front: &'a Lock,
    seq: u16,
    seen: Vec<Header>,
}

impl Storage for Watching<'_, '_> {
    async fn load(&mut self, key: pad_store::Key, out: &mut [u8]) -> Result<Option<usize>, pad_store::Error> {
        let mut buf = [0u8; 512];
        let op = Ep0Op::Collect { seq: self.seq };
        let n = self.front.with(|f| f.control_in(&op.setup(512), &NOW, || 1, &mut buf)).unwrap();
        self.seen.push(header(&buf[..n]));
        self.flash.load(key, out).await
    }
    async fn save(&mut self, key: pad_store::Key, bytes: &[u8]) -> Result<(), pad_store::Error> {
        self.flash.save(key, bytes).await
    }
    async fn remove(&mut self, key: pad_store::Key) -> Result<(), pad_store::Error> {
        self.flash.remove(key).await
    }
    async fn format(&mut self) -> Result<(), pad_store::Error> {
        self.flash.format().await
    }
}

/// While core 1 reads the flash for a `Revert`, a Collect of its seq is
/// Pending (the host waits); one serve answers it.
#[test]
fn revert_is_pending_while_it_reads_then_answers() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let p = record(&profile_rec(SocdCode::FirstWins));
    let mut seq = 0;
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(5), &p)], false);
    seq += 1;
    let mut b = [0u8; MAX_FRAME_LEN];
    let n = Request::Revert(Revert {}).to_frame(Header::request(t, seq), &mut b).unwrap();
    assert!(pad.submit(&b[..n]));
    let Pad { front, svc, cfg, flash, .. } = &mut pad;
    let mut watching = Watching { flash, front, seq, seen: Vec::new() };
    let mut out = [0u8; OUT_LEN];
    let served = block_on(channel::serve(front, svc, cfg, &ENV, &mut watching, &NOW, || 2, &mut out)).unwrap();
    assert_eq!(served.handled.pc, Some(Pc::Reverted));
    assert_eq!(watching.seen.len(), 3 + 2, "the globals, the active slot, slot 5");
    assert!(watching.seen.iter().all(|h| h.is_pending() && h.token == t && h.seq == seq), "{:?}", watching.seen);
    assert!(block_on(channel::serve(front, svc, cfg, &ENV, &mut watching, &NOW, || 2, &mut out)).is_none());
    let f = pad.collect(seq);
    assert!(matches!(reply(&f), Reply::Done { to: 11, .. }), "{:?}", reply(&f));
}

/// Round 11: a switch to a slot with writes in the overlay loads the
/// slot from the flash and lays the writes over it: they are the active
/// profile's unsaved changes (out of the overlay), so their undo is
/// clean, and a later edit is what a save writes.
#[test]
fn a_switch_takes_the_slots_overlay_into_the_ram_config() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::UpPriority));
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(3), &p)], false);
    seq += 1;
    pad.done(t, seq, &Request::SetProfile(SetProfile { slot: 3, persist: false, confirm: None }));
    assert_eq!((pad.cfg.slot, pad.cfg.profile.settings.socd), (3, pad_core::SocdMode::UpPriority));
    assert_eq!(pad.cfg.unsaved_parts().collect::<Vec<_>>(), [config::Part::Profile]);
    assert_ne!(pad.status().flags & status_flags::UNSAVED, 0);
    // A later edit, then a save: the edit is what the flash gets.
    pad.cfg.edit_profile(|p| p.settings.socd = pad_core::SocdMode::FirstWins);
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    assert_eq!(pad.status().flags & status_flags::UNSAVED, 0);
    drop(pad);
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    seq += 1;
    pad.done(t, seq, &Request::SetProfile(SetProfile { slot: 3, persist: false, confirm: None }));
    assert_eq!(pad.cfg.profile.settings.socd, pad_core::SocdMode::FirstWins);

    // Undo: a slot written in the overlay, switched to, its change undone
    // in RAM: nothing unsaved.
    let p = record(&profile_rec(SocdCode::Off));
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(5), &p)], false);
    seq += 1;
    pad.done(t, seq, &Request::SetProfile(SetProfile { slot: 5, persist: false, confirm: None }));
    assert!(pad.cfg.unsaved());
    pad.cfg.edit_profile(|p| *p = factory_default(&MODEL));
    assert!(!pad.svc.unsaved(&pad.cfg));
    pad.publish();
    assert_eq!(pad.status().flags & status_flags::UNSAVED, 0);
}

/// A host's write that sets the active profile to what the flash has is
/// no unsaved change.
#[test]
fn a_host_write_back_to_the_flash_is_clean() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::FirstWins));
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(0), &p)], false);
    assert_ne!(pad.status().flags & status_flags::UNSAVED, 0);
    let back = record(&factory_default(&MODEL).to_record());
    pad.transaction(t, &mut seq, &[(SectionRef::Profile(0), &back)], false);
    assert_eq!(pad.status().flags & status_flags::UNSAVED, 0);
}

// --- the vendor interface and the events ---------------------------------------------

/// Sends a frame over the vendor OUT endpoint in 64-byte packets, and
/// reads what the IN endpoint sends back.
fn vendor(pad: &mut Pad<'_>, frame: &[u8]) -> Vec<Vec<u8>> {
    let mut r = Reassembler::new();
    for p in Packets::new(frame) {
        if let Assembled::Frame(f) = r.push(p) {
            assert!(pad.front.with(|x| x.vendor_frame(f)));
        }
    }
    pad.step();
    let mut out = Vec::new();
    let mut buf = [0u8; MAX_FRAME_LEN];
    while let Some(n) = pad.front.with(|f| f.next_in(&mut buf)) {
        out.push(buf[..n].to_vec());
    }
    out
}

#[test]
fn the_vendor_interface_answers_and_pushes_events() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    // Before a Hello on it: no events pushed.
    channel::push_event(&pad.front, 1, EventKind::GameSlotSet);
    assert!(pad.front.with(|f| f.next_in(&mut [0; MAX_FRAME_LEN])).is_none());
    let mut b = [0u8; MAX_FRAME_LEN];
    let n = Request::Hello(Hello { nonce: 9 }).to_frame(Header::request(0, 0), &mut b).unwrap();
    let got = vendor(&mut pad, &b[..n]);
    let [hello] = &got[..] else { panic!("{got:?}") };
    let Reply::Hello(h) = reply(hello) else { panic!() };
    let t = h.token;
    // A request: its reply on the IN endpoint.
    let n = Request::GetSection(GetSection { section: SectionRef::Global, offset: 0 })
        .to_frame(Header::request(t, 1), &mut b)
        .unwrap();
    let got = vendor(&mut pad, &b[..n]);
    assert!(matches!(reply(&got[0]), Reply::GetSection(_)));
    // The same again: replayed.
    assert_eq!(vendor(&mut pad, &b[..n]), got);
    // Direct reads with a seq.
    let n = Request::Status(Status {}).to_frame(Header::request(t, 2), &mut b).unwrap();
    let got = vendor(&mut pad, &b[..n]);
    assert_eq!(header(&got[0]).seq, 2);
    // Events pushed after the Hello, in batches.
    for i in 0..20 {
        channel::push_event(&pad.front, i, EventKind::ConfigChanged(i));
    }
    let mut buf = [0u8; MAX_FRAME_LEN];
    let mut seqs = Vec::new();
    while let Some(n) = pad.front.with(|f| f.next_in(&mut buf)) {
        assert!(header(&buf[..n]).is_event());
        let Reply::Events(batch) = reply(&buf[..n]) else { panic!() };
        seqs.extend(batch.events.iter().map(|e| e.seq));
    }
    assert_eq!(seqs, (1..21).collect::<Vec<u16>>());
    // A frame that does not decode: an error, not cached.
    let mut f = Header::request(t, 3).to_bytes().to_vec();
    f.extend_from_slice(&[0x82, 0x18, 0x63, 0xA0]);
    let got = vendor(&mut pad, &f);
    assert_eq!(code(&error_of(&got[0])), Code::UnknownMessage);
}

#[test]
fn events_read_on_ep0_and_the_ring_drops_the_oldest() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    pad.hello();
    for i in 0..100u32 {
        channel::push_event(&pad.front, i, EventKind::ConfigChanged(i));
    }
    let Reply::Events(b) = reply(&pad.ep0_in(Ep0Op::Events(Events { since: 0 })).unwrap()) else { panic!() };
    // The ring keeps the last 64: a gap from 0 to 36.
    assert_eq!(b.events.iter().next().unwrap().seq, 36);
    assert_eq!((b.events.len(), b.next, b.more), (16, 52, true));
    let Reply::Events(b) = reply(&pad.ep0_in(Ep0Op::Events(Events { since: 96 })).unwrap()) else { panic!() };
    assert_eq!((b.events.len(), b.next, b.more), (4, 100, false));
    let Reply::Events(b) = reply(&pad.ep0_in(Ep0Op::Events(Events { since: 100 })).unwrap()) else { panic!() };
    assert_eq!((b.events.len(), b.next), (0, 100));
}

#[test]
fn input_edges_name_the_key_and_its_action() {
    let mut cfg = Config::factory(&MODEL);
    cfg.edit_profile(|p| {
        p.shift.set(keys::LEFT, KeyAction::SocdCycle).unwrap();
        p.shift.set(keys::B1, KeyAction::Button(Button::Start)).unwrap();
    });
    let a = Actions::of(&cfg.profile, &MODEL, Mode::XInput);
    let gpio = |k| MODEL.key(k).unwrap().gpio as u32;
    let (b1, left) = (gpio(keys::B1), gpio(keys::LEFT));
    // B1 down in the map, LEFT down in the shift layer.
    let e = RawEdge { time_us: 5, before: 0, after: 1 << b1 | 1 << left, game: 1 << b1, shifted: 1 << left };
    let edges: Vec<_> = a.edges(&e).collect();
    let b1_edge = edges.iter().find(|x| x.key == keys::B1.0).unwrap();
    assert_eq!((b1_edge.down, b1_edge.action), (true, cfg.profile.map.get(keys::B1).copied()));
    let left_edge = edges.iter().find(|x| x.key == keys::LEFT.0).unwrap();
    assert_eq!(left_edge.action, None, "a system action is not a key's action");
    // B1 shifted: Start.
    let e = RawEdge { time_us: 6, before: 1 << b1, after: 0, game: 0, shifted: 1 << b1 };
    let edges: Vec<_> = a.edges(&e).collect();
    assert_eq!((edges[0].down, edges[0].action), (false, Some(KeyAction::Button(Button::Start))));
    // Neither: the Fn key, the layer.
    let e = RawEdge { time_us: 7, before: 0, after: 1 << b1, game: 0, shifted: 0 };
    assert_eq!(a.edges(&e).next().unwrap().action, None);
    // The runtime knows which shift keys are system actions.
    assert_eq!(cfg.runtime(&MODEL, Mode::XInput).shift_system, 1 << left);
    assert_eq!(cfg.runtime(&MODEL, Mode::Learn).shift_system, 0);
}

#[test]
fn config_changes_are_events() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let before = Watch::of(&pad.svc, &pad.cfg, false);
    pad.done(t, 1, &Request::SetMode(SetMode { mode: Some(InputMode::Switch), one_boot: false }));
    let now = Watch::of(&pad.svc, &pad.cfg, true);
    let ev = before.events(&now);
    assert_eq!(
        ev.as_slice(),
        [
            EventKind::ModeChanged(InputMode::Switch),
            EventKind::SystemLayer(true),
            EventKind::ConfigChanged(pad.cfg.generation()),
            EventKind::RestartPending
        ]
    );
}

#[test]
fn the_profile_cycle_skips_empty_and_disabled_slots() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = record(&profile_rec(SocdCode::LastWins));
    let off = record(&ProfileMetaRecord { enabled: Some(false), ..meta_rec("Off") });
    pad.transaction(
        t,
        &mut seq,
        &[(SectionRef::Profile(2), &p), (SectionRef::Profile(5), &p), (SectionRef::ProfileMeta(5), &off)],
        false,
    );
    assert_eq!(pad.svc.cycle(&pad.cfg, true), Some(2));
    assert_eq!(pad.svc.cycle(&pad.cfg, false), Some(2));
    pad.cfg.edit_meta(|m| m.name = heapless::String::try_from("Edited").unwrap());
    // The shift action: no switch over unsaved changes, a message.
    let out = pad_rp_host_tests::layer::shift_action(KeyAction::ProfileNext, &mut pad.cfg, Some(2));
    assert_eq!((out.switch, out.message), (None, Some(pad_rp_host_tests::layer::Message::Unsaved)));
}

// --- a host's change on the OLED (owner, 2026-10-27) ------------------------

fn global_rec(brightness: u8) -> Vec<u8> {
    record(&GlobalRecord { schema: Some(SCHEMA_VERSION), led_brightness: Some(brightness), ..GlobalRecord::default() })
}

/// The changes name themselves for the banner; the reads, `Begin`, `Put`,
/// a restart and an error do not.
#[test]
fn a_change_from_the_pc_asks_for_a_banner_a_read_does_not() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    // The reads: EP0's direct reads, a vendor Status, GetSection.
    pad.status();
    pad.profiles();
    let mut b = [0u8; MAX_FRAME_LEN];
    let n = Request::Status(Status {}).to_frame(Header::request(t, 900), &mut b).unwrap();
    vendor(&mut pad, &b[..n]);
    pad.section(t, &mut seq, SectionRef::Global);
    assert_eq!(pad.pcs, [], "reads");
    // A transaction: only its Apply.
    let g = global_rec(40);
    pad.transaction(t, &mut seq, &[(SectionRef::Global, &g)], false);
    assert_eq!(pad.pcs, [Pc::Applied]);
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    seq += 1;
    pad.done(t, seq, &Request::SetMode(SetMode { mode: Some(InputMode::Hid), one_boot: true }));
    seq += 1;
    pad.done(t, seq, &Request::Revert(Revert {}));
    assert_eq!(pad.pcs, [Pc::Applied, Pc::Saved, Pc::Mode(Mode::Hid), Pc::Reverted]);
    // An error changes nothing and shows nothing; nor does a restart.
    pad.pcs.clear();
    seq += 1;
    pad.error(t, seq, &Request::SetProfile(SetProfile { slot: 9, persist: false, confirm: None }));
    seq += 1;
    pad.done(t, seq, &Request::Restart(Restart { into: Some(RestartTarget::Bootsel) }));
    assert_eq!(pad.pcs, []);
    // A retry is answered from the cache: no second banner.
    let req = Request::SetProfileMeta(SetProfileMeta { slot: 0, name: WireText::new("Once"), enabled: None });
    let n = req.to_frame(Header::request(t, 500), &mut b).unwrap();
    assert!(pad.submit(&b[..n]));
    pad.step();
    assert!(pad.submit(&b[..n]));
    pad.step();
    assert_eq!(pad.pcs, [Pc::Renamed(0)]);
}

/// One screen frame as `screen.rs` plans it (no layer page): the panel
/// dark in zen off unless a banner shows. Whether the frame went out, and
/// the command after it.
fn frame(panel: &mut Panel, banner: &Banner, now_ms: u64) -> (bool, Option<u8>) {
    let (flush, cmd) = panel.plan(Panel::dark(zen::shown(), false, banner.at(now_ms).is_some()));
    if let Some(c) = cmd {
        panel.sent(c);
    }
    (flush, cmd)
}

/// What the config service does after it served the requests: a change
/// shows as a message.
fn serve_into(pad: &mut Pad<'_>, banner: &mut Banner, now_ms: u64) {
    for pc in core::mem::take(&mut pad.pcs) {
        banner.show(Message::Pc(pc), now_ms);
    }
}

/// Zen off (the OLED and the LEDs off): `led_brightness` set from the PC
/// wakes the panel for the banner, `PC / applied`, for MESSAGE_MS; then
/// the panel goes off again. The zen state stays off all along (the LEDs
/// read it: they stay off). A read in off does nothing. In zen the
/// banner shows over the minimal screen and zen stays.
///
/// One test for both: the zen state is one static in this binary.
#[test]
fn a_pc_change_shows_briefly_in_zen_and_in_off() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let mut panel = Panel::new();
    let mut banner = Banner::NONE;
    let ms = u64::from(MESSAGE_MS);

    // Off: two taps (normal, zen, off); the panel goes dark.
    zen::tap();
    zen::tap();
    assert_eq!(zen::state(), Calm::Off);
    assert_eq!(frame(&mut panel, &banner, 0), (false, Some(DISPLAY_OFF)));

    // A read: nothing; the panel stays off.
    pad.section(t, &mut seq, SectionRef::Global);
    serve_into(&mut pad, &mut banner, 100);
    assert_eq!(frame(&mut panel, &banner, 100), (false, None));

    // `pad:set led_brightness=40`: a transaction of the global section.
    let g = global_rec(40);
    pad.transaction(t, &mut seq, &[(SectionRef::Global, &g)], false);
    assert_eq!(pad.cfg.global.led_brightness, 40);
    serve_into(&mut pad, &mut banner, 1000);
    assert_eq!(
        banner.at(1000).map(pad_rp_host_tests::layer::Message::text),
        Some(("PC", "applied".try_into().unwrap()))
    );
    // The banner's frame, then display-on; frames while it lasts.
    assert_eq!(frame(&mut panel, &banner, 1000), (true, Some(DISPLAY_ON)));
    assert!(panel.lit());
    assert_eq!(frame(&mut panel, &banner, 1000 + ms - 1), (true, None));
    assert_eq!((zen::state(), zen::shown()), (Calm::Off, Calm::Off), "the zen state does not change");
    assert_eq!(zen::shown().led_level(40), 0, "the LEDs stay off");
    // Then off again, and it stays off.
    assert_eq!(frame(&mut panel, &banner, 1000 + ms), (false, Some(DISPLAY_OFF)));
    assert_eq!(frame(&mut panel, &banner, 5000), (false, None));
    assert_eq!(zen::state(), Calm::Off);

    // Zen (the minimal screen): the panel lit throughout, the banner over
    // it for MESSAGE_MS, zen kept.
    zen::tap(); // normal
    zen::tap(); // zen
    assert_eq!(zen::state(), Calm::Zen);
    assert_eq!(frame(&mut panel, &banner, 6000), (true, Some(DISPLAY_ON)));
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    serve_into(&mut pad, &mut banner, 7000);
    assert_eq!(banner.at(7000).map(pad_rp_host_tests::layer::Message::text), Some(("PC", "saved".try_into().unwrap())));
    assert_eq!(frame(&mut panel, &banner, 7000), (true, None));
    assert_eq!(banner.at(7000 + ms), None, "gone after MESSAGE_MS");
    assert_eq!(frame(&mut panel, &banner, 7000 + ms), (true, None));
    assert_eq!(zen::state(), Calm::Zen, "zen stays");
    zen::tap();
    zen::tap();
    assert_eq!(zen::state(), Calm::Normal);
}

/// Each change's banner fits in every theme.
#[test]
fn the_pc_banners_fit_in_every_theme() {
    use pad_screen::FrameBuffer;
    let all = [
        Pc::Applied,
        Pc::Saved,
        Pc::Reverted,
        Pc::Profile(15),
        Pc::Mode(Mode::Switch),
        Pc::Mode(Mode::XInput),
        Pc::Renamed(15),
        Pc::Cleared(15),
        Pc::PresetCleared,
        Pc::GameSlotOff,
    ];
    assert_eq!(Message::Pc(Pc::Profile(1)).text().1.as_str(), "profile P2");
    assert_eq!(Message::Pc(Pc::Mode(Mode::Hid)).text().1.as_str(), "mode HID");
    for theme in pad_screen::themes::THEMES {
        for pc in all {
            let (title, value) = Message::Pc(pc).text();
            let mut fb = FrameBuffer::new();
            assert!(pad_screen::draw_banner(&mut fb, theme, title, &value).unwrap(), "{} {pc:?}", theme.id);
        }
    }
}
