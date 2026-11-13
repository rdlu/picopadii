//! `get global`, `set global`, `save` and `revert` on a scripted EP0: a
//! small pad that keeps a Global record in "RAM" and in "flash" as the
//! firmware does (`GetSection` gives the full record, `Apply` resolves
//! and validates, `Save` writes the sparse record), with the faults the
//! tests turn on: `300 Busy` stalls, Pending collects, `302` on `Save`,
//! a refused `Apply`, a config change between the read and `Begin`.

#![allow(clippy::result_large_err, reason = "the scripted pad answers with the wire's `Error`, as the firmware does")]

use padctl::global::{self, Saved, SetOptions};
use padii_boards::{Board, Model};
use padii_client::*;
use padii_proto::ep0::{Ep0Op, Setup};
use padii_proto::frame::{Header, MAX_FRAME_LEN};
use padii_proto::msg::*;
use padii_proto::padii_config::{GlobalRecord, decode_section, encode_section};
use padii_proto::session::Seq;
use padii_proto::{Code, Error, Reply, Request, StatusReply, crc32, decode_request_frame};

const TOKEN: u32 = 0x1357_9BDF;
/// The confirm token of the scripted pad's `302`.
const NEWER_TOKEN: u32 = 0xC0FF_EE01;

fn s16() -> (&'static Board, &'static Model) {
    global::model_of("haute42-cosmox", "haute42-s16").unwrap()
}

fn info() -> PadInfo {
    PadInfo {
        major: padii_proto::MAJOR,
        minor: padii_proto::MINOR,
        token: TOKEN,
        build_id: "test".into(),
        board: "haute42-cosmox".into(),
        board_name: "Haute42 COSMOX".into(),
        model_id: "haute42-s16".into(),
        board_uid: [0; 8],
        caps: Cap::ALL.iter().map(|c| *c as u16).collect(),
        modes: vec![padii_proto::InputMode::XInput],
        model_hash: 0,
        key_count: 16,
        slot_count: 16,
        name_len: 16,
        staging_len: 4096,
        led_preset_count: 16,
        unsaved_sections: Some(16),
        staged_sections: Some(40),
        name: Some("Haute42 S16 313E".into()),
        profile_name: None,
        variant_name: None,
        macro_name_len: None,
        variant_short_len: None,
    }
}

fn enc(rec: &GlobalRecord) -> Vec<u8> {
    let mut b = [0u8; 600];
    let n = encode_section(rec, &mut b).unwrap();
    b[..n].to_vec()
}

fn dec(bytes: &[u8]) -> GlobalRecord {
    decode_section(bytes).unwrap()
}

/// The record a pad gives for `rec` in RAM: resolved, then full.
fn full(rec: &GlobalRecord) -> Vec<u8> {
    enc(&rec.resolve(s16().1).unwrap().to_record())
}

/// The owner's pad: `fn_hold_ms` 5000 saved, the rest at the defaults.
fn owners_flash() -> Vec<u8> {
    enc(&GlobalRecord { schema: Some(1), fn_hold_ms: Some(5000), ..GlobalRecord::default() })
}

#[derive(Default)]
struct Txn {
    generation: u32,
    staged: Vec<u8>,
    sections: Vec<(SectionRef, usize, usize)>,
}

struct Sim {
    /// The full record in RAM (what `GetSection` reads).
    ram: Vec<u8>,
    /// The sparse record in flash (what a save writes).
    flash: Vec<u8>,
    config_gen: u32,
    txn: Option<Txn>,
    /// The last request's seq and reply frame, and the Pending frames
    /// still to send for it.
    reply: Option<(u16, Vec<u8>)>,
    pending_left: usize,
    last_result: u16,
    // The faults.
    busy_submits: usize,
    pending: usize,
    newer: bool,
    refuse_apply: Option<Error>,
    /// The pad's own change between the read and `Begin` (once).
    change_before_begin: bool,
    /// The bytes per `SectionData` part.
    chunk: usize,
    // What happened.
    requests: Vec<String>,
    puts: Vec<(SectionRef, u16, usize)>,
    applies: Vec<Apply>,
    saves: Vec<Option<u32>>,
    stalls: usize,
    pauses: usize,
}

impl Sim {
    fn new(flash: Vec<u8>) -> Self {
        let ram = full(&dec(&flash));
        Self {
            ram,
            flash,
            config_gen: 7,
            txn: None,
            reply: None,
            pending_left: 0,
            last_result: 0,
            busy_submits: 0,
            pending: 0,
            newer: false,
            refuse_apply: None,
            change_before_begin: false,
            chunk: CHUNK_LEN,
            requests: Vec::new(),
            puts: Vec::new(),
            applies: Vec::new(),
            saves: Vec::new(),
            stalls: 0,
            pauses: 0,
        }
    }

    fn ram(&self) -> GlobalRecord {
        dec(&self.ram)
    }

    fn flash(&self) -> GlobalRecord {
        dec(&self.flash)
    }

    fn unsaved(&self) -> bool {
        self.ram != full(&self.flash())
    }

    fn work(&mut self, req: Request<'_>) -> Result<Reply<'static>, Error> {
        let (_, model) = s16();
        let live = Done { effect: Some(Effect::Live), ..Done::default() };
        let id = req.id();
        let done = |d: Result<Done, Error>| d.map(|done| Reply::Done { to: id, done });
        match req {
            Request::GetSection(g) => {
                assert_eq!(g.section, SectionRef::Global);
                let off = g.offset as usize;
                if off > self.ram.len() {
                    return Err(Error::with_text(Code::BadOffset));
                }
                let end = (off + self.chunk).min(self.ram.len());
                // The part borrows: leak it (a test).
                let bytes: &'static [u8] = Box::leak(self.ram[off..end].to_vec().into_boxed_slice());
                Ok(Reply::GetSection(SectionData {
                    section: g.section,
                    offset: g.offset,
                    total: self.ram.len() as u16,
                    bytes,
                    crc: crc32(&self.ram),
                    config_gen: self.config_gen,
                }))
            }
            Request::Begin(b) => {
                if std::mem::take(&mut self.change_before_begin) {
                    self.config_gen += 1;
                }
                if b.expect_config_gen != self.config_gen {
                    return Err(Error::with_text(Code::ConfigChanged));
                }
                self.txn = Some(Txn { generation: self.config_gen, ..Txn::default() });
                done(Ok(Done { config_gen: Some(self.config_gen), ..live }))
            }
            Request::Put(p) => {
                self.puts.push((p.section, p.offset, p.bytes.len()));
                let t = self.txn.as_mut().ok_or_else(|| Error::with_text(Code::NoTransaction))?;
                let staged_here = match t.sections.last() {
                    Some((s, _, len)) if *s == p.section && p.offset > 0 => *len,
                    _ => 0,
                };
                if p.offset as usize != staged_here {
                    return Err(Error::with_text(Code::BadOffset));
                }
                if staged_here == 0 {
                    t.sections.push((p.section, t.staged.len(), 0));
                }
                t.sections.last_mut().unwrap().2 += p.bytes.len();
                t.staged.extend_from_slice(p.bytes);
                done(Ok(Done { staged: Some(t.staged.len() as u16), ..Done::default() }))
            }
            Request::Apply(a) => {
                self.applies.push(a);
                let t = self.txn.take().ok_or_else(|| Error::with_text(Code::NoTransaction))?;
                if a.len as usize != t.staged.len() {
                    return Err(Error::with_text(Code::BadLength));
                }
                if a.crc != crc32(&t.staged) {
                    return Err(Error::with_text(Code::BadCrc));
                }
                if t.generation != self.config_gen {
                    return Err(Error::with_text(Code::ConfigChanged));
                }
                if let Some(e) = self.refuse_apply.take() {
                    return Err(e);
                }
                for (s, start, len) in &t.sections {
                    if *s != SectionRef::Global {
                        continue;
                    }
                    let rec: GlobalRecord =
                        decode_section(&t.staged[*start..start + len]).map_err(|e| Error::from_codec(&e))?;
                    let g = rec.resolve(model).map_err(|e| Error::from_config(&e))?;
                    self.ram = enc(&g.to_record());
                }
                self.config_gen += 1;
                done(Ok(Done { config_gen: Some(self.config_gen), ..live }))
            }
            Request::Save(s) => {
                self.saves.push(s.force);
                if self.newer && s.force != Some(NEWER_TOKEN) {
                    return Err(Error { confirm_token: Some(NEWER_TOKEN), ..Error::with_text(Code::NewerConfig) });
                }
                self.newer = false;
                self.flash = enc(&self.ram().resolve(model).unwrap().to_sparse_record(model));
                done(Ok(Done { config_gen: Some(self.config_gen), ..live }))
            }
            Request::Revert(_) => {
                self.ram = full(&self.flash());
                self.txn = None;
                self.config_gen += 1;
                done(Ok(Done { config_gen: Some(self.config_gen), ..live }))
            }
            other => panic!("the scripted pad does not take {other:?}"),
        }
    }

    fn status(&self) -> Vec<u8> {
        let s = StatusReply {
            mode: Some(padii_proto::InputMode::XInput),
            profile: 0,
            flags: if self.unsaved() { status_flags::UNSAVED } else { 0 },
            uptime_ms: 1,
            config_gen: self.config_gen,
            profiles_gen: 1,
            last_result: self.last_result,
            event_seq: 0,
            // A pad built before 2026-10-28: no unsaved sections, no next mode.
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
}

impl Ep0 for Sim {
    fn control_in(&mut self, setup: Setup) -> Result<Vec<u8>, TransportError> {
        assert_eq!(setup.length as usize, MAX_FRAME_LEN);
        match Ep0Op::parse(&setup).expect("a channel request") {
            Ep0Op::Status => Ok(self.status()),
            Ep0Op::Collect { seq } => {
                let (s, frame) = self.reply.as_ref().expect("a Collect after a Submit");
                assert_eq!(seq, *s, "Collect asks for the submitted seq");
                if self.pending_left > 0 {
                    self.pending_left -= 1;
                    return Ok(Header::pending(TOKEN, seq).to_bytes().to_vec());
                }
                Ok(frame.clone())
            }
            op => panic!("unexpected {op:?}"),
        }
    }

    fn control_out(&mut self, setup: Setup, data: &[u8]) -> Result<(), TransportError> {
        assert_eq!(Ep0Op::parse(&setup), Some(Ep0Op::Submit));
        if self.busy_submits > 0 {
            self.busy_submits -= 1;
            self.stalls += 1;
            self.last_result = Code::Busy as u16;
            return Err(TransportError::Stall);
        }
        let (h, req) = decode_request_frame(data).expect("a request frame");
        assert_eq!(h.token, TOKEN);
        self.requests.push(format!("{:?}", req).split(['(', ' ']).next().unwrap().to_string());
        let r = self.work(req);
        let reply = match r {
            Ok(r) => r,
            Err(e) => Reply::Error(e),
        };
        self.last_result = match &reply {
            Reply::Error(e) => e.code,
            _ => 0,
        };
        let mut b = [0u8; MAX_FRAME_LEN];
        let n = reply.to_frame(Header::reply(h.token, h.seq), &mut b).unwrap();
        self.reply = Some((h.seq, b[..n].to_vec()));
        self.pending_left = self.pending;
        Ok(())
    }

    fn pause(&mut self) {
        self.pauses += 1;
    }
}

fn set(sim: Sim, edits: &[&str], opts: SetOptions) -> (Client<Sim>, Result<global::SetOutcome, String>, Vec<String>) {
    let mut c = Client::new(sim);
    let edits: Vec<String> = edits.iter().map(std::string::ToString::to_string).collect();
    let mut log = Vec::new();
    let r = global::set_global(&mut c, &info(), &mut Seq::new(100), &edits, opts, &mut |s| log.push(s));
    (c, r, log)
}

const SAVE: SetOptions = SetOptions { save: true, force: false };

#[test]
fn get_global_names_each_field_and_whether_it_is_set() {
    let (board, model) = s16();
    let mut c = Client::new(Sim::new(owners_flash()));
    let (rec, config_gen) = global::read(&mut c, &info(), &mut Seq::new(1)).unwrap();
    assert_eq!(config_gen, 7);
    assert_eq!(rec.fn_hold_ms, Some(5000));
    let lines = global::lines(&rec, board, model).unwrap();
    let fhm = lines.iter().find(|l| l.field == "fn_hold_ms").unwrap();
    assert_eq!((fhm.value.as_str(), fhm.set.as_deref()), ("5000", Some("3000")));
    for l in lines.iter().filter(|l| l.field != "fn_hold_ms") {
        assert_eq!(l.set, None, "{l:?}: the factory value");
    }
    let names: Vec<_> = lines.iter().map(|l| l.field).collect();
    for f in global::FIELDS {
        assert!(names.contains(&f), "{f} shown");
    }
    let t = global::show(&lines);
    assert!(t.contains("fn_hold_ms") && t.contains("set (default 3000)"), "{t}");
    assert!(t.contains("turbo_rate") && t.contains("theme's own"), "{t}");
}

#[test]
fn a_section_read_in_many_parts_is_joined() {
    let mut sim = Sim::new(owners_flash());
    sim.chunk = 16;
    let total = sim.ram.len();
    let mut c = Client::new(sim);
    let s = c.get_section(&info(), &mut Seq::new(1), SectionRef::Global).unwrap();
    assert_eq!(s.bytes, c.dev.ram);
    assert_eq!(c.dev.requests.len(), total.div_ceil(16));
}

#[test]
fn fn_hold_ms_back_to_the_default_and_saved() {
    let (c, r, log) = set(Sim::new(owners_flash()), &["fn_hold_ms=default"], SAVE);
    let out = r.unwrap();
    assert!(out.written);
    assert_eq!(out.saved, Saved::Saved);
    assert_eq!(out.before.fn_hold_ms, Some(5000));
    assert_eq!(out.after.fn_hold_ms, Some(3000), "read back: the firmware default");
    // Read, Begin, Put, Apply, Save, read back.
    assert_eq!(c.dev.requests, ["GetSection", "Begin", "Put", "Apply", "Save", "GetSection"]);
    // The record sent had the field unset, the rest as read.
    let mut sent = out.before.clone();
    sent.fn_hold_ms = None;
    assert_eq!(c.dev.applies[0].len as usize, enc(&sent).len());
    assert_eq!(c.dev.applies[0].crc, crc32(&enc(&sent)));
    // The flash's sparse record no longer has it: the default applies.
    assert_eq!(c.dev.flash().fn_hold_ms, None);
    assert!(!c.dev.unsaved());
    assert!(log.iter().any(|l| l.contains("saved to flash")), "{log:?}");
}

#[test]
fn several_fields_at_once_and_no_save() {
    let edits = ["turbo_rate=20", "led_brightness=80", "sidebar=icons", "inverted_bar=true", "keep_layer_open=on"];
    let (c, r, log) = set(Sim::new(owners_flash()), &edits, SetOptions { save: false, force: false });
    let out = r.unwrap();
    assert_eq!(out.saved, Saved::NotAsked);
    let a = &out.after;
    assert_eq!(
        (a.turbo_rate, a.led_brightness, a.sidebar, a.inverted_bar, a.keep_layer_open),
        (Some(20), Some(80), Some(padii_proto::padii_config::Sidebar::Icons), Some(true), Some(true))
    );
    assert!(c.dev.saves.is_empty(), "--no-save sends no Save");
    assert_eq!(c.dev.flash(), dec(&owners_flash()), "the flash as it was");
    assert!(c.dev.unsaved());
    assert!(log.iter().any(|l| l.contains("--no-save")), "{log:?}");
}

/// Round 15: `zen_tap` (Global field 14) off, then back to the default:
/// a set field while off, nothing of it in the flash once on again.
#[test]
fn zen_tap_off_and_back() {
    let (c, r, _) = set(Sim::new(owners_flash()), &["zen_tap=off"], SAVE);
    let out = r.unwrap();
    assert_eq!((out.before.zen_tap, out.after.zen_tap), (None, Some(false)));
    assert_eq!(c.dev.flash().zen_tap, Some(false));
    let (c, r, _) = set(c.dev, &["zen_tap=default"], SAVE);
    r.unwrap();
    assert_eq!(c.dev.flash().zen_tap, None);
    assert!(global::set(&mut GlobalRecord::default(), "zen_tap=maybe").is_err());
}

/// 2026-11-08: `added` (Global field 20): relay, then merge (shown as
/// stored with no effect yet), then back to the default (off, nothing in
/// the flash).
#[test]
fn added_relay_merge_and_back() {
    use padii_proto::padii_config::Added;
    let (c, r, _) = set(Sim::new(owners_flash()), &["added=relay"], SAVE);
    let out = r.unwrap();
    assert_eq!((out.before.added, out.after.added), (None, Some(Added::Relay)));
    assert_eq!(c.dev.flash().added, Some(Added::Relay));
    let (board, model) = s16();
    let lines = global::lines(&out.after, board, model).unwrap();
    let line = lines.iter().find(|l| l.field == "added").unwrap();
    assert_eq!((line.value.as_str(), line.set.as_deref()), ("relay", Some("off")));
    let (c, r, _) = set(c.dev, &["added=merge"], SAVE);
    let lines = global::lines(&r.unwrap().after, board, model).unwrap();
    let line = lines.iter().find(|l| l.field == "added").unwrap();
    assert_eq!(line.value, "merge", "{line:?}");
    let (c, r, _) = set(c.dev, &["added=default"], SAVE);
    r.unwrap();
    assert_eq!(c.dev.flash().added, None);
    assert!(global::set(&mut GlobalRecord::default(), "added=on").is_err());
}

/// 2026-11-02: the pad's name (Global field 19): set, shown by `get
/// global`, then cleared with `name=` (nothing of it in the flash).
#[test]
fn name_set_and_cleared() {
    let (c, r, _) = set(Sim::new(owners_flash()), &["name=  Pad do Rodrigo "], SAVE);
    let out = r.unwrap();
    let want = padii_proto::padii_config::WireText::new("Pad do Rodrigo");
    assert_eq!((out.before.name, out.after.name.clone()), (None, want.clone()));
    assert_eq!(c.dev.flash().name, want);
    let (board, model) = s16();
    let lines = global::lines(&out.after, board, model).unwrap();
    let line = lines.iter().find(|l| l.field == "name").unwrap();
    assert_eq!(line.value, "\"Pad do Rodrigo\"");
    assert!(line.set.is_some());
    let (c, r, _) = set(c.dev, &["name="], SAVE);
    r.unwrap();
    assert_eq!(c.dev.flash().name, None);
    let (_, r, _) = set(c.dev, &["name=default"], SAVE);
    assert_eq!(r.unwrap().after.name, None);
    // 25 bytes: refused by padctl before anything is sent.
    let e = global::set(&mut GlobalRecord::default(), "name=O pad arcade do Rodrigo!!").unwrap_err();
    assert!(e.contains("longer than 24 bytes"), "{e}");
}

#[test]
fn default_mode_and_theme() {
    let (c, r, log) = set(Sim::new(owners_flash()), &["default_mode=hid", "theme=tiny8"], SAVE);
    let out = r.unwrap();
    assert_eq!(out.after.default_mode, Some(padii_proto::InputMode::Hid));
    assert_eq!(c.dev.flash().theme.unwrap(), padii_proto::padii_config::WireText::new("tiny8").unwrap());
    assert!(log.iter().any(|l| l.contains("next plug-in")), "{log:?}");
    // Back to the defaults: nothing of them left in the flash.
    let (c, r, _) = set(c.dev, &["default_mode=default", "theme=default"], SAVE);
    r.unwrap();
    assert_eq!((c.dev.flash().default_mode, c.dev.flash().theme), (None, None));
}

#[test]
fn bad_values_are_refused_before_anything_is_sent() {
    for (edit, want) in [
        ("fn_hold_ms=50", "global.fn_hold_ms: out of range (500–10000)"),
        ("fn_hold_ms=60000", "global.fn_hold_ms: out of range (500–10000)"),
        ("turbo_rate=31", "global.turbo_rate: out of range"),
        ("led_brightness=101", "global.led_brightness: out of range"),
        ("default_profile=16", "global.default_profile: out of range"),
    ] {
        let (c, r, _) = set(Sim::new(owners_flash()), &[edit], SAVE);
        let e = r.unwrap_err();
        assert!(e.contains(want) && e.contains("not sent"), "{edit}: {e}");
        // Only the read went out: no transaction.
        assert_eq!(c.dev.requests, ["GetSection"], "{edit}");
    }
    for edit in [
        "fn_hold_ms=abc",
        "fn_hold_ms=-1",
        "nope=1",
        "fn_hold_ms",
        "sidebar=left",
        "default_mode=learn",
        "inverted_bar=maybe",
        "theme=a-theme-id-much-longer-than-24",
    ] {
        let (c, r, _) = set(Sim::new(owners_flash()), &[edit], SAVE);
        assert!(r.is_err(), "{edit}");
        assert!(c.dev.requests.is_empty(), "{edit}: a bad edit sends nothing");
    }
}

#[test]
fn a_refused_apply_changes_nothing() {
    // The pad's own validation (a value the host could not check, or a
    // host that skipped it): the client gets the error, nothing changes.
    let mut sim = Sim::new(owners_flash());
    let before = sim.ram.clone();
    let mut c = Client::new(sim);
    let bad = enc(&GlobalRecord { fn_hold_ms: Some(50), ..GlobalRecord::default() });
    let r = c.write(&info(), &mut Seq::new(1), 7, &[(SectionRef::Global, &bad)]);
    let Err(ClientError::Refused(e)) = r else { panic!("{r:?}") };
    assert_eq!(e.code(), Some(Code::OutOfRange));
    assert!(e.to_string().contains("global.fn_hold_ms"), "{e}");
    assert_eq!(c.dev.ram, before);
    sim = c.dev;

    // Through set_global: the pad refuses the Apply (216, a preset check
    // padctl does not do); no Save follows.
    sim.refuse_apply = Some(Error::from_config(&padii_proto::padii_config::ConfigError {
        section: padii_proto::padii_config::SectionId::Global,
        field: "led_colours",
        key: None,
        kind: padii_proto::padii_config::ErrorKind::NoPreset,
    }));
    let (c, r, _) = set(sim, &["fn_hold_ms=default"], SAVE);
    let e = r.unwrap_err();
    assert!(e.contains("216") && e.contains("nothing changed"), "{e}");
    assert!(c.dev.saves.is_empty());
    assert_eq!(c.dev.ram().fn_hold_ms, Some(5000));
}

#[test]
fn busy_and_pending_are_waited_out() {
    let mut sim = Sim::new(owners_flash());
    sim.busy_submits = 3;
    sim.pending = 2;
    let (c, r, _) = set(sim, &["fn_hold_ms=default"], SAVE);
    r.unwrap();
    assert_eq!(c.dev.stalls, 3);
    // 3 Busy pauses, and 2 Pending pauses for each of the 6 requests.
    assert_eq!(c.dev.pauses, 3 + 2 * 6);
    assert_eq!(c.dev.flash().fn_hold_ms, None);
}

#[test]
fn a_pad_that_stays_pending_is_an_unknown_result() {
    let mut sim = Sim::new(owners_flash());
    sim.pending = COLLECT_TRIES + 1;
    let mut c = Client::new(sim);
    let r = c.save(&info(), &mut Seq::new(1), None);
    let Err(ClientError::Protocol(e)) = r else { panic!("{r:?}") };
    assert!(matches!(e, ProtocolError::NoReply { .. }), "{e:?}");
    assert!(e.to_string().contains("unknown"), "{e}");
}

#[test]
fn newer_config_without_force_is_explained_and_not_saved() {
    let mut sim = Sim::new(owners_flash());
    sim.newer = true;
    let (c, r, _) = set(sim, &["fn_hold_ms=default"], SAVE);
    let e = r.unwrap_err();
    assert!(e.contains("302") && e.contains("--force") && e.contains("newer firmware"), "{e}");
    assert!(e.contains("live in RAM"), "{e}");
    assert_eq!(c.dev.saves, [None], "one Save, no force");
    assert_eq!(c.dev.flash().fn_hold_ms, Some(5000), "the flash as it was");
    assert_eq!(c.dev.ram().fn_hold_ms, Some(3000), "applied in RAM");
}

#[test]
fn newer_config_with_force_saves_with_the_token() {
    let mut sim = Sim::new(owners_flash());
    sim.newer = true;
    let (c, r, log) = set(sim, &["fn_hold_ms=default"], SetOptions { save: true, force: true });
    assert_eq!(r.unwrap().saved, Saved::Forced);
    assert_eq!(c.dev.saves, [None, Some(NEWER_TOKEN)]);
    assert_eq!(c.dev.flash().fn_hold_ms, None);
    assert!(log.iter().any(|l| l.contains("--force")), "{log:?}");
}

#[test]
fn a_change_on_the_pad_between_read_and_write_is_301() {
    let mut sim = Sim::new(owners_flash());
    sim.change_before_begin = true;
    let (c, r, _) = set(sim, &["fn_hold_ms=default"], SAVE);
    let e = r.unwrap_err();
    assert!(e.contains("301") && e.contains("run the command again"), "{e}");
    assert_eq!(c.dev.requests, ["GetSection", "Begin"]);
}

#[test]
fn nothing_to_change_still_saves() {
    // RAM already at the default (an earlier --no-save), the flash not.
    let mut sim = Sim::new(owners_flash());
    sim.ram = full(&GlobalRecord::default());
    let (c, r, log) = set(sim, &["fn_hold_ms=default"], SAVE);
    let out = r.unwrap();
    assert!(!out.written);
    assert_eq!(c.dev.requests, ["GetSection", "Save", "GetSection"]);
    assert_eq!(c.dev.flash().fn_hold_ms, None);
    assert!(log.iter().any(|l| l.contains("nothing to write")), "{log:?}");
}

#[test]
fn a_long_section_is_put_in_chunks() {
    // 600 bytes (a full profile's maximum): two Puts, 448 and 152, at
    // offsets 0 and 448; Apply has the length and CRC of all of it.
    let bytes: Vec<u8> = (0..600u32).map(|i| (i * 7) as u8).collect();
    let mut c = Client::new(Sim::new(owners_flash()));
    c.write(&info(), &mut Seq::new(1), 7, &[(SectionRef::Profile(1), &bytes)]).unwrap();
    assert_eq!(c.dev.puts, [(SectionRef::Profile(1), 0, CHUNK_LEN), (SectionRef::Profile(1), CHUNK_LEN as u16, 152)]);
    assert_eq!(c.dev.applies, [Apply { len: 600, crc: crc32(&bytes) }]);
}

#[test]
fn revert_drops_the_unsaved_change() {
    let (c, r, _) = set(Sim::new(owners_flash()), &["fn_hold_ms=4000"], SetOptions { save: false, force: false });
    r.unwrap();
    let mut c = Client::new(c.dev);
    assert_eq!(c.dev.ram().fn_hold_ms, Some(4000));
    c.revert(&info(), &mut Seq::new(9)).unwrap();
    assert_eq!(c.dev.ram().fn_hold_ms, Some(5000));
    assert!(!c.dev.unsaved());
}

#[test]
fn no_transactions_capability_no_request() {
    let mut i = info();
    i.caps.retain(|c| *c != Cap::Transactions as u16);
    let mut c = Client::new(Sim::new(owners_flash()));
    assert!(matches!(c.save(&i, &mut Seq::new(1), None), Err(ClientError::NoCap(Cap::Transactions))));
    assert!(matches!(c.revert(&i, &mut Seq::new(1)), Err(ClientError::NoCap(Cap::Transactions))));
    assert!(c.dev.requests.is_empty());
}
