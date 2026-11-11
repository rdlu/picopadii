//! The capture log on the channel (2026-11-11): `GetCapture` gives the
//! log in parts of `CHUNK_LEN`, `total` 0 with no log, `210` past the
//! end; `ClearCapture` erases it; `Hello` lists the capability.

mod pad;

use pad::*;
use pad_proto::{CaptureData, ClearCapture, GetCapture};

/// The pad's storage with a capture log on the flash.
struct WithLog<'a, 'f> {
    flash: &'a mut Flash<'f>,
    log: Vec<u8>,
}

impl Storage for WithLog<'_, '_> {
    async fn load(&mut self, key: pad_store::Key, out: &mut [u8]) -> Result<Option<usize>, pad_store::Error> {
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
    async fn image(&mut self, slot: u8, part: ImagePart, out: &mut [u8]) -> Option<usize> {
        self.flash.image(slot, part, out).await
    }
    fn image_hash(&mut self, slot: u8, part: ImagePart) -> Option<u32> {
        self.flash.image_hash(slot, part)
    }
    async fn write_images(&mut self, slot: u8, parts: [Option<&[u8]>; 3]) -> Result<(), Code> {
        self.flash.write_images(slot, parts).await
    }
    fn usage(&mut self) -> Option<pad_store::Usage> {
        self.flash.usage()
    }
    fn capture(&mut self) -> &[u8] {
        &self.log
    }
    async fn clear_capture(&mut self) -> Result<(), Code> {
        self.log.clear();
        Ok(())
    }
}

/// Submit, serve with `store`, collect: the reply frame.
fn request(pad: &mut Pad, store: &mut Vec<u8>, token: u32, seq: u16, req: &Request<'_>) -> Vec<u8> {
    let mut b = [0u8; MAX_FRAME_LEN];
    let n = req.to_frame(Header::request(token, seq), &mut b).unwrap();
    assert!(pad.submit(&b[..n]), "submit stalled");
    let Pad { front, svc, cfg, flash, .. } = pad;
    let mut with = WithLog { flash, log: std::mem::take(store) };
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
    *store = with.log;
    pad.collect(seq)
}

fn part(f: &[u8]) -> (u32, u32, Vec<u8>) {
    let Reply::GetCapture(CaptureData { total, offset, bytes }) = reply(f) else { panic!("{:?}", reply(f)) };
    (total, offset, bytes.to_vec())
}

#[test]
fn the_log_reads_in_parts_and_clears() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut log: Vec<u8> = (0..1000u32).map(|i| i as u8).collect();
    let mut got = Vec::new();
    for (seq, offset) in [(1, 0), (2, 448), (3, 896)] {
        let f = request(&mut pad, &mut log, t, seq, &Request::GetCapture(GetCapture { offset }));
        let (total, at, bytes) = part(&f);
        assert_eq!((total, at), (1000, offset));
        got.extend(bytes);
    }
    assert_eq!(got, log);
    // At the end: no bytes; past it: 210.
    let f = request(&mut pad, &mut log, t, 4, &Request::GetCapture(GetCapture { offset: 1000 }));
    assert_eq!(part(&f), (1000, 1000, Vec::new()));
    let f = request(&mut pad, &mut log, t, 5, &Request::GetCapture(GetCapture { offset: 1001 }));
    assert_eq!(error_of(&f).code, Code::BadOffset as u16);
    // The clear: a Done, then no log.
    let f = request(&mut pad, &mut log, t, 6, &Request::ClearCapture(ClearCapture {}));
    assert!(matches!(reply(&f), Reply::Done { to: 30, .. }), "{:?}", reply(&f));
    let f = request(&mut pad, &mut log, t, 7, &Request::GetCapture(GetCapture { offset: 0 }));
    assert_eq!(part(&f), (0, 0, Vec::new()));
    // No banner for a read or a clear.
    assert!(pad.pcs.is_empty(), "{:?}", pad.pcs);
}

/// The default storage (vpad, a test pad) has no log, and its clear is
/// `500`; every build lists the capability.
#[test]
fn a_storage_with_no_capture() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let f = pad.request(t, 1, &Request::GetCapture(GetCapture { offset: 0 }));
    assert_eq!(part(&f), (0, 0, Vec::new()));
    let f = pad.request(t, 2, &Request::ClearCapture(ClearCapture {}));
    assert_eq!(error_of(&f).code, Code::NotSupported as u16);
    assert!(channel::capabilities(&ENV).has(Cap::Capture));
}
