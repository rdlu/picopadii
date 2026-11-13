//! The capture log on the channel (2026-11-11): `GetCapture` gives the
//! log in parts of `CHUNK_LEN`, `total` 0 with no log, `210` past the
//! end; `ClearCapture` erases it and the arm marker; `ArmCapture` writes
//! the marker and `GetCapture` shows it; `Hello` lists the capabilities.

mod pad;

use pad::*;
use padii_proto::{ArmCapture, CaptureData, ClearCapture, GetCapture};

/// The pad's storage with a capture log on the flash.
struct WithLog<'a, 'f> {
    flash: &'a mut Flash<'f>,
    log: Vec<u8>,
    armed: bool,
    recording: Option<u32>,
}

impl Storage for WithLog<'_, '_> {
    async fn load(&mut self, key: padii_store::Key, out: &mut [u8]) -> Result<Option<usize>, padii_store::Error> {
        self.flash.load(key, out).await
    }
    async fn save(&mut self, key: padii_store::Key, bytes: &[u8]) -> Result<(), padii_store::Error> {
        self.flash.save(key, bytes).await
    }
    async fn remove(&mut self, key: padii_store::Key) -> Result<(), padii_store::Error> {
        self.flash.remove(key).await
    }
    async fn format(&mut self) -> Result<(), padii_store::Error> {
        self.flash.format().await
    }
    async fn image(&mut self, slot: u8, part: ImagePart, out: &mut [u8]) -> Option<usize> {
        self.flash.image(slot, part, out).await
    }
    fn image_hash(&mut self, slot: u8, part: ImagePart) -> Option<u32> {
        self.flash.image_hash(slot, part)
    }
    async fn write_images(&mut self, slot: u8, parts: [Option<&[u8]>; 3]) -> Result<(), Code> {
        self.flash.write_images(slot, parts).await
    }
    fn usage(&mut self) -> Option<padii_store::Usage> {
        self.flash.usage()
    }
    fn capture(&mut self) -> &[u8] {
        &self.log
    }
    async fn clear_capture(&mut self) -> Result<(), Code> {
        self.log.clear();
        self.armed = false;
        Ok(())
    }
    fn capture_armed(&mut self) -> bool {
        self.armed
    }
    async fn arm_capture(&mut self) -> Result<(), Code> {
        self.armed = true;
        Ok(())
    }
    fn capture_recording(&mut self) -> Option<u32> {
        self.recording
    }
}

/// The flash of [`request`]: the log and the arm marker.
#[derive(Default)]
struct Area {
    log: Vec<u8>,
    armed: bool,
    /// A capture of this boot that is not saved yet: its entries.
    recording: Option<u32>,
}

/// Submit, serve with `area`, collect: the reply frame.
fn request(pad: &mut Pad, area: &mut Area, token: u32, seq: u16, req: &Request<'_>) -> Vec<u8> {
    let mut b = [0u8; MAX_FRAME_LEN];
    let n = req.to_frame(Header::request(token, seq), &mut b).unwrap();
    assert!(pad.submit(&b[..n]), "submit stalled");
    let Pad { front, svc, cfg, flash, .. } = pad;
    let mut with = WithLog { flash, log: std::mem::take(&mut area.log), armed: area.armed, recording: area.recording };
    let mut out = [0u8; OUT_LEN];
    block_on(channel::serve(
        front,
        svc,
        cfg,
        &ENV,
        &mut with,
        &NOW,
        || 2,
        &mut out,
        channel::Publish { layer: false, hello: None },
    ))
    .unwrap();
    area.log = with.log;
    area.armed = with.armed;
    pad.collect(seq)
}

fn part(f: &[u8]) -> (u32, u32, Vec<u8>) {
    let Reply::GetCapture(CaptureData { total, offset, bytes, .. }) = reply(f) else { panic!("{:?}", reply(f)) };
    (total, offset, bytes.to_vec())
}

fn armed(f: &[u8]) -> bool {
    let Reply::GetCapture(CaptureData { armed, .. }) = reply(f) else { panic!("{:?}", reply(f)) };
    armed
}

fn recording(f: &[u8]) -> Option<u32> {
    let Reply::GetCapture(CaptureData { recording, .. }) = reply(f) else { panic!("{:?}", reply(f)) };
    recording
}

/// While the capture of this boot records (round K, K10), the flash has
/// no log yet: `total` 0, and `recording` gives the entries so far. Once
/// it is saved, the log reads and `recording` is not set.
#[test]
fn a_capture_that_records_says_so() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut area = Area { log: Vec::new(), armed: false, recording: Some(78) };
    let f = f_get(&mut pad, &mut area, t, 1);
    assert_eq!(part(&f), (0, 0, Vec::new()));
    assert_eq!(recording(&f), Some(78));
    assert!(!armed(&f));
    // Saved: the log, and no `recording`.
    area = Area { log: vec![0x55; 40], armed: false, recording: None };
    let f = f_get(&mut pad, &mut area, t, 2);
    assert_eq!(part(&f).0, 40);
    assert_eq!(recording(&f), None);
}

#[test]
fn the_log_reads_in_parts_and_clears() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let log: Vec<u8> = (0..1000u32).map(|i| i as u8).collect();
    let mut area = Area { log: log.clone(), armed: false, recording: None };
    let mut got = Vec::new();
    for (seq, offset) in [(1, 0), (2, 448), (3, 896)] {
        let f = request(&mut pad, &mut area, t, seq, &Request::GetCapture(GetCapture { offset }));
        let (total, at, bytes) = part(&f);
        assert_eq!((total, at), (1000, offset));
        got.extend(bytes);
    }
    assert_eq!(got, log);
    // At the end: no bytes; past it: 210.
    let f = request(&mut pad, &mut area, t, 4, &Request::GetCapture(GetCapture { offset: 1000 }));
    assert_eq!(part(&f), (1000, 1000, Vec::new()));
    let f = request(&mut pad, &mut area, t, 5, &Request::GetCapture(GetCapture { offset: 1001 }));
    assert_eq!(error_of(&f).code, Code::BadOffset as u16);
    // The arm: a Done; the log stays, and the read shows the marker.
    assert!(!armed(&f_get(&mut pad, &mut area, t, 6)));
    let f = request(&mut pad, &mut area, t, 7, &Request::ArmCapture(ArmCapture {}));
    assert!(matches!(reply(&f), Reply::Done { to: 31, .. }), "{:?}", reply(&f));
    let f = f_get(&mut pad, &mut area, t, 8);
    assert!(armed(&f));
    assert_eq!(part(&f).0, 1000);
    // The clear: a Done, then no log and no marker.
    let f = request(&mut pad, &mut area, t, 9, &Request::ClearCapture(ClearCapture {}));
    assert!(matches!(reply(&f), Reply::Done { to: 30, .. }), "{:?}", reply(&f));
    let f = f_get(&mut pad, &mut area, t, 10);
    assert_eq!(part(&f), (0, 0, Vec::new()));
    assert!(!armed(&f));
    // No banner for a read or a clear.
    assert!(pad.pcs.is_empty(), "{:?}", pad.pcs);
}

/// A `GetCapture` of the log's start.
fn f_get(pad: &mut Pad, area: &mut Area, t: u32, seq: u16) -> Vec<u8> {
    request(pad, area, t, seq, &Request::GetCapture(GetCapture { offset: 0 }))
}

/// The default storage (vpad, a test pad) has no log, and its clear and
/// its arm are `500`; every build lists the capabilities.
#[test]
fn a_storage_with_no_capture() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let f = pad.request(t, 1, &Request::GetCapture(GetCapture { offset: 0 }));
    assert_eq!(part(&f), (0, 0, Vec::new()));
    assert!(!armed(&f));
    let f = pad.request(t, 2, &Request::ClearCapture(ClearCapture {}));
    assert_eq!(error_of(&f).code, Code::NotSupported as u16);
    let f = pad.request(t, 3, &Request::ArmCapture(ArmCapture {}));
    assert_eq!(error_of(&f).code, Code::NotSupported as u16);
    assert!(channel::capabilities(&ENV).has(Cap::Capture));
    assert!(channel::capabilities(&ENV).has(Cap::CaptureArm));
}

/// Round K, K5: the menu's Default mode (Switch 2 Pro), Save, then
/// Maintenance → Capture → Start (the arm), Back, Home, as the config
/// service carries the outcomes out (`config_service::carry_out`: the
/// arm, then the save). After the Save nothing is unsaved, and the arm
/// and the close change nothing in the config.
#[test]
fn the_menu_save_then_the_arm_leaves_nothing_unsaved() {
    use pad_rp_host_tests::layer::{EXIT, Layer, OK, Open, Outcome};
    use pad_rp_host_tests::menu::{Entry, MenuPage, entries};
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    // The owner's pad: XInput++ as the saved default mode.
    pad.cfg.edit_global(|g| g.default_mode = InputMode::XInputPlus);
    block_on(pad.svc.save_local(&mut pad.cfg, &ENV, &mut pad.flash, false)).unwrap();
    let mut area = Area::default();
    let ctx = pad_rp_host_tests::layer::Ctx {
        model: &MODEL,
        running: Mode::XInputPlus,
        themes: &["modern-b"],
        present: 1,
        zen: Calm::Normal,
        about_last: u8::MAX,
    };
    let mut layer = Layer::new();
    // Each key as the config service takes it: the press, then the
    // outcome's arm and save.
    let key = |layer: &mut Layer, pad: &mut Pad, area: &mut Area, k| -> Outcome {
        let out = layer.press(k, &mut pad.cfg, &ctx);
        let Pad { svc, cfg, flash, .. } = pad;
        let mut with =
            WithLog { flash, log: std::mem::take(&mut area.log), armed: area.armed, recording: area.recording };
        if out.arm_capture {
            block_on(with.arm_capture()).unwrap();
        }
        if out.save {
            block_on(svc.save_local(cfg, &ENV, &mut with, false)).unwrap();
        }
        area.armed = with.armed;
        pad.publish();
        out
    };
    layer.open(Open::Menu, 0);
    let at = entries(&MODEL).iter().position(|x| *x == Entry::DefaultMode).unwrap();
    for _ in 0..at {
        key(&mut layer, &mut pad, &mut area, keys::DOWN);
    }
    key(&mut layer, &mut pad, &mut area, OK);
    assert_eq!(layer.menu.page, MenuPage::DefaultMode { at: 0 });
    key(&mut layer, &mut pad, &mut area, keys::DOWN);
    key(&mut layer, &mut pad, &mut area, keys::DOWN);
    assert!(key(&mut layer, &mut pad, &mut area, OK).changed);
    assert_eq!(pad.cfg.global.default_mode, InputMode::Switch2Pro);
    assert_ne!(pad.status().flags & status_flags::UNSAVED_GLOBAL, 0);
    // Save: the list's next entry.
    key(&mut layer, &mut pad, &mut area, keys::DOWN);
    assert!(key(&mut layer, &mut pad, &mut area, OK).save);
    assert_eq!(pad.status().flags & (status_flags::UNSAVED | status_flags::UNSAVED_GLOBAL), 0);
    // Maintenance → Capture → Start; Back, Home.
    key(&mut layer, &mut pad, &mut area, keys::DOWN);
    key(&mut layer, &mut pad, &mut area, OK);
    key(&mut layer, &mut pad, &mut area, keys::DOWN);
    key(&mut layer, &mut pad, &mut area, keys::DOWN);
    key(&mut layer, &mut pad, &mut area, OK);
    assert_eq!(layer.menu.page, MenuPage::Capture);
    assert!(key(&mut layer, &mut pad, &mut area, OK).arm_capture);
    assert!(area.armed);
    key(&mut layer, &mut pad, &mut area, keys::S1);
    assert!(key(&mut layer, &mut pad, &mut area, EXIT).close);
    let s = pad.status();
    assert_eq!(s.flags & (status_flags::UNSAVED | status_flags::UNSAVED_GLOBAL), 0, "{:#x}", s.flags);
    assert_eq!(pad.cfg.global.default_mode, InputMode::Switch2Pro);
}
