//! The channel's test pad, shared by the channel tests: the firmware's
//! USB side (`front.rs`) and core 1's work (`channel/`), with a fake USB
//! (setup packets and data on EP0, frames on the vendor interface) and
//! padii-store's mock flash in place of core 0.
//!
//! Each test file uses a part of it, and the imports are for all of them.
#![allow(dead_code, unused_imports, reason = "each test file uses a part of the harness")]

#[path = "../../../../crates/padii-store/tests/common/mod.rs"]
pub mod mock;

pub use core::cell::RefCell;
pub use mock::{MockFlash, block_on};
pub use pad_rp_host_tests::board::{BOARD, MODEL, keys};
pub use pad_rp_host_tests::channel::{self, Actions, After, Env, FrontLock, OUT_LEN, RawEdge, Service, Storage, Watch};
pub use pad_rp_host_tests::config::{self, Config};
pub use pad_rp_host_tests::front::{Cbor, EVENT_BYTES, Front, Now};
pub use pad_rp_host_tests::layer::{Banner, MESSAGE_MS, Message, Pc};
pub use pad_rp_host_tests::mode::Mode;
pub use pad_rp_host_tests::zen::{self, Calm, DISPLAY_OFF, DISPLAY_ON, Panel};
pub use padii_config::*;
pub use padii_proto::ep0::{Ep0Op, Setup};
pub use padii_proto::frame::{Assembled, Header, MAX_FRAME_LEN, Packets, Reassembler};
pub use padii_proto::msg::*;
pub use padii_proto::{Code, Error, Reply, Request, SectionReader, decode_reply_frame};
pub use padii_store::{RP2040_REGION, Store};

/// The store, and how many loads core 1 asked for (on the pad, each is a
/// hand-off to core 0, and a key the store lacks is a scan of the map),
/// and the image region in RAM (2026-11-06).
pub struct Flash<'a>(pub Store<&'a mut MockFlash>, pub u32, pub Box<channel::RamImages>);

impl Storage for Flash<'_> {
    async fn load(&mut self, key: padii_store::Key, out: &mut [u8]) -> Result<Option<usize>, padii_store::Error> {
        self.1 += 1;
        self.0.load(key, out).await
    }
    async fn save(&mut self, key: padii_store::Key, bytes: &[u8]) -> Result<(), padii_store::Error> {
        self.0.store(key, bytes).await
    }
    async fn remove(&mut self, key: padii_store::Key) -> Result<(), padii_store::Error> {
        self.0.remove(key).await
    }
    async fn format(&mut self) -> Result<(), padii_store::Error> {
        self.2.erase_all();
        self.0.format().await
    }
    async fn image(&mut self, slot: u8, part: ImagePart, out: &mut [u8]) -> Option<usize> {
        self.2.image(slot, part, out)
    }
    fn image_hash(&mut self, slot: u8, part: ImagePart) -> Option<u32> {
        self.2.hash(slot, part)
    }
    async fn write_images(&mut self, slot: u8, parts: [Option<&[u8]>; 3]) -> Result<(), Code> {
        self.2.write(slot, parts)
    }
    fn usage(&mut self) -> Option<padii_store::Usage> {
        self.0.usage()
    }
    // The variants area (2026-11-11), in RAM.
    async fn load_variant(&mut self, id: u8, out: &mut [u8]) -> Result<Option<usize>, Code> {
        self.2.variants.load(id, out)
    }
    async fn save_variant(&mut self, id: u8, bytes: &[u8]) -> Result<(), Code> {
        self.2.variants.save(id, bytes)
    }
    async fn remove_variant(&mut self, id: u8) -> Result<(), Code> {
        self.2.variants.remove(id);
        Ok(())
    }
    fn variant_len(&mut self, id: u8) -> Option<u16> {
        Some(self.2.variants.len(id))
    }
    fn variant_usage(&mut self) -> Option<(padii_store::Usage, u16)> {
        Some(self.2.variants.usage())
    }
}

pub struct Lock(pub RefCell<Front>);

impl FrontLock for Lock {
    fn with<R>(&self, f: impl FnOnce(&mut Front) -> R) -> R {
        f(&mut self.0.borrow_mut())
    }
}

pub const ENV: Env = Env { board: &BOARD, model: &MODEL, running: Mode::XInput, vendor: true };
pub const NOW: Now = Now { uptime_ms: 1234, pins: 0, buttons: 0, dpad: 0 };

pub struct Pad<'a> {
    pub front: Lock,
    pub svc: Service,
    pub cfg: Config,
    pub flash: Flash<'a>,
    /// What the last request asked the firmware to do after its reply.
    pub after: After,
    pub runtime_posts: u32,
    /// The banners the requests asked for (2026-10-27), in order.
    pub pcs: Vec<Pc>,
    /// The Hello reply's pad name, as core 1 keeps it (2026-11-02).
    pub hello_name: channel::HelloName,
}

/// The Hello facts of the test pad.
pub const HELLO_INFO: channel::HelloInfo<'static> =
    channel::HelloInfo { build_id: "test+", board_uid: [1, 2, 3, 4, 5, 6, 7, 8] };

pub fn put_section<R: Record>(store: &mut Store<&mut MockFlash>, id: SectionId, rec: &R) {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(rec, &mut buf).unwrap();
    block_on(store.store(config::key(id).unwrap(), &buf[..n])).unwrap();
}

impl<'a> Pad<'a> {
    pub fn boot(flash: &'a mut MockFlash) -> Self {
        let (mut store, _) = block_on(Store::open(flash, RP2040_REGION)).unwrap();
        let cfg = block_on(config::boot(&mut store, &MODEL, None)).config;
        let mut flash = Flash(store, 0, Box::default());
        let mut svc = Service::new(0xC0FFEE);
        block_on(svc.boot(&mut flash, &ENV));
        let front = Lock(RefCell::new(Front::new()));
        let mut hello_name = channel::HelloName::new();
        assert!(hello_name.publish(&front, &ENV, &HELLO_INFO, &cfg));
        front.with(|f| f.set_keys(MODEL.keys.iter().map(|k| (k.gpio, k.id.0))));
        let mut pad =
            Self { front, svc, cfg, flash, after: After::Nothing, runtime_posts: 0, pcs: Vec::new(), hello_name };
        pad.publish();
        pad
    }

    pub fn publish(&mut self) {
        channel::publish(&self.front, &mut self.svc, &self.cfg, &ENV, false);
    }

    /// An EP0 IN request: the reply, or `None` for a stall.
    pub fn ep0_in(&mut self, op: Ep0Op) -> Option<Vec<u8>> {
        let mut buf = [0u8; 512];
        let n = self.front.with(|f| f.control_in(&op.setup(512), &NOW, || 0x5EED_0001, &mut buf))?;
        Some(buf[..n].to_vec())
    }

    /// EP0 Submit: taken, or stalled.
    pub fn submit(&mut self, frame: &[u8]) -> bool {
        let setup = Ep0Op::Submit.setup(frame.len() as u16);
        self.front.with(|f| f.control_out(&setup, frame)).unwrap()
    }

    /// Core 1 serves the requests that wait. Nothing is published after
    /// a request: `serve` publishes the direct reads' data before the
    /// reply (2026-11-10), so each test checks that a read after a
    /// reply shows the write.
    pub fn step(&mut self) {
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
            channel::Publish { layer: false, hello: Some((&mut self.hello_name, &HELLO_INFO)) },
        )) {
            if s.handled.runtime {
                self.runtime_posts += 1;
            }
            self.after = s.handled.after;
            self.pcs.extend(s.handled.pc);
        }
    }

    pub fn collect(&mut self, seq: u16) -> Vec<u8> {
        self.ep0_in(Ep0Op::Collect { seq }).unwrap()
    }

    pub fn hello(&mut self) -> u32 {
        let f = self.ep0_in(Ep0Op::Hello(Hello { nonce: 0x0102 })).unwrap();
        match decode_reply_frame(&f).unwrap() {
            padii_proto::Incoming::Reply(_, Reply::Hello(h)) => {
                assert_eq!(h.nonce, 0x0102);
                h.token
            }
            other => panic!("{other:?}"),
        }
    }

    /// Submit, serve, collect: the reply frame.
    pub fn request(&mut self, token: u32, seq: u16, req: &Request<'_>) -> Vec<u8> {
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

    pub fn done(&mut self, token: u32, seq: u16, req: &Request<'_>) -> Done {
        let f = self.request(token, seq, req);
        match decode_reply_frame(&f).unwrap() {
            padii_proto::Incoming::Reply(_, Reply::Done { to, done }) if to == req.id() => done,
            other => panic!("{req:?}: {other:?}"),
        }
    }

    pub fn error(&mut self, token: u32, seq: u16, req: &Request<'_>) -> Error {
        let f = self.request(token, seq, req);
        error_of(&f)
    }

    pub fn status(&mut self) -> StatusReply {
        match reply(&self.ep0_in(Ep0Op::Status).unwrap()) {
            Reply::Status(s) => s,
            other => panic!("{other:?}"),
        }
    }

    pub fn profiles(&mut self) -> Vec<ProfileEntry> {
        match reply(&self.ep0_in(Ep0Op::ListProfiles(ListProfiles { first: 0 })).unwrap()) {
            Reply::ListProfiles(l) => l.entries.iter().cloned().collect(),
            other => panic!("{other:?}"),
        }
    }

    /// Reads a whole section with GetSection parts.
    pub fn section(&mut self, token: u32, seq: &mut u16, section: SectionRef) -> Vec<u8> {
        let mut buf = vec![0u8; 4096];
        let mut r = SectionReader::new(section, &mut buf);
        while let Some(g) = r.next() {
            *seq += 1;
            let f = self.request(token, *seq, &Request::GetSection(g));
            let Ok(padii_proto::Incoming::Reply(_, Reply::GetSection(d))) = decode_reply_frame(&f) else {
                panic!("{:?}", decode_reply_frame(&f))
            };
            r.push(&d).unwrap();
        }
        r.bytes().unwrap().to_vec()
    }

    /// Stages `parts` and applies them, with the right length and CRC
    /// (or `bad_crc`).
    pub fn transaction(&mut self, token: u32, seq: &mut u16, parts: &[(SectionRef, &[u8])], bad_crc: bool) -> Vec<u8> {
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
        let crc = padii_proto::crc32(&all) ^ u32::from(bad_crc);
        *seq += 1;
        self.request(token, *seq, &Request::Apply(Apply { len: all.len() as u32, crc }))
    }
}

pub fn header(f: &[u8]) -> Header {
    Header::from_bytes(f[..8].try_into().unwrap())
}

pub fn reply(f: &[u8]) -> Reply<'_> {
    match decode_reply_frame(f).unwrap() {
        padii_proto::Incoming::Reply(_, r) => r,
        other => panic!("{other:?}"),
    }
}

pub fn error_of(f: &[u8]) -> Error {
    match reply(f) {
        Reply::Error(e) => e,
        other => panic!("not an error: {other:?}"),
    }
}

pub fn code(e: &Error) -> Code {
    e.code().unwrap()
}

pub fn record<R: Record>(rec: &R) -> Vec<u8> {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(rec, &mut buf).unwrap();
    buf[..n].to_vec()
}

pub fn profile_rec(socd: SocdCode) -> ProfileRecord {
    ProfileRecord { schema: Some(SCHEMA_VERSION), socd: Some(socd), ..ProfileRecord::default() }
}

pub fn meta_rec(name: &str) -> ProfileMetaRecord {
    ProfileMetaRecord { schema: Some(SCHEMA_VERSION), name: WireText::new(name), enabled: Some(true) }
}
