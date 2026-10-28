//! `get profile`, `set profile` and `preset list|get|put|clear` (M3
//! round 18): the value parsing, and the flows on a scripted EP0 pad
//! that keeps the profile and preset sections in "RAM" and "flash" as
//! the firmware does (`GetSection` gives the full record, an empty slot
//! total 0; `Apply` resolves and checks the preset slots; `Save` copies
//! RAM to flash).
//!
//! The bytes padctl sends are checked against pad-config's and
//! pad-proto's golden fixtures, not against padctl's own encoding.

#![allow(clippy::result_large_err, reason = "the scripted pad answers with the wire's `Error`, as the firmware does")]

use pad_boards::haute42_cosmox::keys;
use pad_boards::{Board, Model};
use pad_proto::ep0::{Ep0Op, Setup};
use pad_proto::frame::{HEADER_LEN, Header, MAX_FRAME_LEN};
use pad_proto::msg::*;
use pad_proto::pad_config::{
    DEFAULT_RUMBLE_COLOUR, LedEffect, LedPresetRecord, LedRef, LedSetting, ProfileRecord, Rgb, RumbleLeds, SectionId,
    Slot, decode_section, encode_section, factory_default,
};
use pad_proto::session::Seq;
use pad_proto::{Code, Error, Reply, Request, StatusReply, crc32, decode_request_frame};
use padctl::client::*;
use padctl::global::{self, Saved, SetOptions};
use padctl::{leds, preset, profile};
use std::io;
use std::path::PathBuf;

const TOKEN: u32 = 0x1357_9BDF;
const SAVE: SetOptions = SetOptions { save: true, force: false };

fn s16() -> (&'static Board, &'static Model) {
    global::model_of("haute42-cosmox", "haute42-s16").unwrap()
}

fn info() -> PadInfo {
    PadInfo {
        major: pad_proto::MAJOR,
        minor: pad_proto::MINOR,
        token: TOKEN,
        build_id: "test".into(),
        board: "haute42-cosmox".into(),
        board_name: "Haute42 COSMOX".into(),
        model_id: "haute42-s16".into(),
        board_uid: [0; 8],
        caps: Cap::ALL.iter().map(|c| *c as u16).collect(),
        modes: vec![pad_proto::InputMode::XInput],
    }
}

fn read_fixture(dir: &str, name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates").join(dir).join("tests/fixtures").join(name);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// pad-config's golden section bytes.
fn config_fixture(name: &str) -> Vec<u8> {
    read_fixture("pad-config", name)
}

/// pad-proto's golden message bytes (no frame header).
fn proto_fixture(name: &str) -> Vec<u8> {
    read_fixture("pad-proto", name)
}

fn frame(header: Header, message: &[u8]) -> Vec<u8> {
    let mut f = header.to_bytes().to_vec();
    f.extend_from_slice(message);
    f
}

fn enc<R: pad_proto::pad_config::Record>(rec: &R) -> Vec<u8> {
    let mut b = [0u8; 600];
    let n = encode_section(rec, &mut b).unwrap();
    b[..n].to_vec()
}

fn edits(e: &[&str]) -> Vec<String> {
    e.iter().map(std::string::ToString::to_string).collect()
}

// --- the value parsing --------------------------------------------------------

#[test]
fn effects_by_name_and_code() {
    for (text, want) in [
        ("rainbow", LedEffect::Rainbow),
        ("Rainbow", LedEffect::Rainbow),
        ("four-colours", LedEffect::FourColours),
        ("Four Colours", LedEffect::FourColours),
        ("FOUR_COLOURS", LedEffect::FourColours),
        ("fourcolours", LedEffect::FourColours),
        ("18", LedEffect::Lavender),
        ("0", LedEffect::Pressed),
        ("clear-purple", LedEffect::ClearPurple),
    ] {
        assert_eq!(leds::effect(text), Ok(want), "{text}");
    }
    for bad in ["", "rainbows", "5", "99", "custom:1"] {
        assert!(leds::effect(bad).is_err(), "{bad}");
    }
    // Every effect's own name reads back as itself.
    for e in LedEffect::ALL {
        assert_eq!(leds::effect(e.name()), Ok(e));
        assert_eq!(leds::effect(&e.code().to_string()), Ok(e));
    }
    assert_eq!(leds::animation("chase"), Ok(LedEffect::Chase));
    let e = leds::animation("four-colours").unwrap_err();
    assert!(e.contains("not an animation"), "{e}");
}

#[test]
fn led_refs_settings_and_slots() {
    assert_eq!(leds::led_ref("custom:3"), Ok(LedRef::Custom(3)));
    assert_eq!(leds::led_ref("Custom: 15"), Ok(LedRef::Custom(15)));
    assert_eq!(leds::led_ref("jewels"), Ok(LedRef::Builtin(LedEffect::Jewels)));
    assert!(leds::led_ref("custom:16").is_err());
    assert!(leds::led_ref("custom:x").is_err());
    assert_eq!(leds::led_setting("from-profile"), Ok(LedSetting::FromProfile));
    assert_eq!(leds::led_setting("From Profile"), Ok(LedSetting::FromProfile));
    assert_eq!(leds::led_setting("custom:2"), Ok(LedSetting::Custom(2)));
    assert_eq!(leds::led_setting("ripple"), Ok(LedSetting::Builtin(LedEffect::Ripple)));
    assert_eq!(leds::show_ref(LedRef::Builtin(LedEffect::FourColours)), "Four Colours (16)");
    assert_eq!(leds::show_ref(LedRef::Custom(4)), "custom:4");
}

#[test]
fn colours_and_rumble() {
    for t in ["#40C0B0", "0x40c0b0", "40C0B0", " #40c0b0 "] {
        assert_eq!(leds::rgb(t), Ok(Rgb(0x40_C0B0)), "{t}");
    }
    for bad in ["#40C0B", "#40C0B0FF", "red", "#GGGGGG", ""] {
        assert!(leds::rgb(bad).is_err(), "{bad}");
    }
    assert_eq!(leds::rumble("off"), Ok(RumbleLeds::Off));
    assert_eq!(leds::rumble("Dim"), Ok(RumbleLeds::Dim));
    assert_eq!(leds::rumble("colour"), Ok(RumbleLeds::Colour(DEFAULT_RUMBLE_COLOUR)));
    assert_eq!(leds::rumble("color"), Ok(RumbleLeds::Colour(Rgb(0x40_C0B0))));
    assert_eq!(leds::rumble("colour:#102030"), Ok(RumbleLeds::Colour(Rgb(0x10_2030))));
    assert_eq!(leds::rumble("colour:0x102030"), Ok(RumbleLeds::Colour(Rgb(0x10_2030))));
    for bad in ["bright", "off:#102030", "colour:#1020", ""] {
        assert!(leds::rumble(bad).is_err(), "{bad}");
    }
    assert_eq!(leds::show_rumble(RumbleLeds::Colour(DEFAULT_RUMBLE_COLOUR)), "colour:#40C0B0");
}

#[test]
fn keys_by_the_boards_input_name() {
    let (board, model) = s16();
    assert_eq!(leds::key("b1", board, model), Ok(keys::B1));
    assert_eq!(leds::key("B1", board, model), Ok(keys::B1));
    assert_eq!(leds::key("turbo", board, model).map(|k| leds::key_name(k, board)), Ok("turbo".into()));
    let e = leds::key("x9", board, model).unwrap_err();
    assert!(e.contains("not a key") && e.contains("b1"), "{e}");
}

#[test]
fn profile_slots_and_edits() {
    assert_eq!(profile::slot("0"), Ok(0));
    assert_eq!(profile::slot("15"), Ok(15));
    assert!(profile::slot("16").unwrap_err().contains("0-based"));
    assert!(profile::slot("one").is_err());
    let mut r = ProfileRecord::default();
    profile::set(&mut r, "leds=rainbow").unwrap();
    profile::set(&mut r, "rumble_leds=colour:#FF8000").unwrap();
    assert_eq!(r.leds, Some(LedRef::Builtin(LedEffect::Rainbow)));
    assert_eq!(r.rumble_leds, Some(RumbleLeds::Colour(Rgb(0xFF_8000))));
    profile::set(&mut r, "leds=default").unwrap();
    profile::set(&mut r, "rumble_leds=default").unwrap();
    assert_eq!((r.leds, r.rumble_leds), (None, None));
    for bad in ["socd=neutral", "leds", "leds=nope", "rumble_leds=loud"] {
        assert!(profile::set(&mut r, bad).is_err(), "{bad}");
    }
    assert!(profile::check_edits(&[]).is_err());
}

#[test]
fn preset_edits() {
    let (board, model) = s16();
    let mut r = LedPresetRecord::default();
    preset::set(&mut r, "colours=all:#202020,b1:#FF0000", board, model).unwrap();
    let m = r.colours.as_ref().unwrap();
    assert_eq!(m.len(), model.keys.len(), "every key of the model");
    assert_eq!(m.get(keys::B1), Some(&Rgb(0xFF_0000)), "a later entry wins");
    assert_eq!(m.get(keys::B2), Some(&Rgb(0x20_2020)));
    preset::set(&mut r, "colours=none", board, model).unwrap();
    assert!(r.colours.as_ref().unwrap().is_empty());
    preset::set(&mut r, "pressed=#FFFFFF", board, model).unwrap();
    preset::set(&mut r, "pressed=default", board, model).unwrap();
    assert_eq!(r.pressed, None);
    for bad in [
        "effect=four-colours",
        "colours=b1",
        "colours=x9:#FF0000",
        "colours=b1:red",
        "name=a-name-longer-than-16",
        "speed=fast",
        "brightness=5",
    ] {
        assert!(preset::set(&mut LedPresetRecord::default(), bad, board, model).is_err(), "{bad}");
    }
    assert!(leds::slot("16").is_err());
}

// --- the scripted pad -----------------------------------------------------------

/// The sections by ID (`SectionId` has no `Ord` or `Hash`).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Store(Vec<(SectionId, Vec<u8>)>);

impl Store {
    fn insert(&mut self, id: SectionId, bytes: Vec<u8>) {
        self.remove(&id);
        self.0.push((id, bytes));
    }

    fn get(&self, id: &SectionId) -> Option<&Vec<u8>> {
        self.0.iter().find(|(s, _)| s == id).map(|(_, b)| b)
    }

    fn contains_key(&self, id: &SectionId) -> bool {
        self.get(id).is_some()
    }

    fn remove(&mut self, id: &SectionId) {
        self.0.retain(|(s, _)| s != id);
    }

    fn iter(&self) -> impl Iterator<Item = (&SectionId, &Vec<u8>)> {
        self.0.iter().map(|(s, b)| (s, b))
    }
}

/// What `ClearLedPreset` and `ListLedPresets` answer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Canned {
    /// Computed from the sections.
    No,
    /// pad-proto's fixture (`20-list-led-presets`, `19-clear-led-preset`
    /// or `00-error-preset-in-use`).
    Fixture,
}

struct Sim {
    /// RAM: the full record of each section that has one.
    ram: Store,
    flash: Store,
    config_gen: u32,
    staged: Vec<(SectionRef, Vec<u8>)>,
    reply: Option<(u16, Vec<u8>)>,
    list: Canned,
    clear: Option<&'static str>,
    requests: Vec<String>,
    puts: Vec<(SectionRef, Vec<u8>)>,
    clear_bodies: Vec<Vec<u8>>,
}

impl Sim {
    /// Slot 0 holds the factory profile, nothing else.
    fn new() -> Self {
        let (_, model) = s16();
        let mut ram = Store::default();
        ram.insert(SectionId::Profile(0), enc(&factory_default(model).to_record()));
        Self {
            flash: ram.clone(),
            ram,
            config_gen: 7,
            staged: Vec::new(),
            reply: None,
            list: Canned::No,
            clear: None,
            requests: Vec::new(),
            puts: Vec::new(),
            clear_bodies: Vec::new(),
        }
    }

    fn with_preset(mut self, slot: u8) -> Self {
        let bytes = config_fixture("led-preset-s16.cbor");
        self.ram.insert(SectionId::LedPreset(slot), bytes.clone());
        self.flash.insert(SectionId::LedPreset(slot), bytes);
        self
    }

    fn has_preset(&self, n: u8) -> bool {
        self.ram.contains_key(&SectionId::LedPreset(n))
    }

    fn profile(&self, n: u8) -> ProfileRecord {
        decode_section(self.ram.get(&SectionId::Profile(n)).unwrap()).unwrap()
    }

    fn work(&mut self, req: Request<'_>) -> Result<Reply<'static>, Error> {
        let (_, model) = s16();
        let id = req.id();
        let live = Done { effect: Some(Effect::Live), config_gen: Some(self.config_gen), ..Done::default() };
        match req {
            Request::GetSection(g) => {
                let id = g.section.section_id().unwrap();
                let bytes = self.ram.get(&id).cloned().unwrap_or_default();
                let off = g.offset as usize;
                let end = (off + CHUNK_LEN).min(bytes.len());
                let part: &'static [u8] = Box::leak(bytes[off..end].to_vec().into_boxed_slice());
                Ok(Reply::GetSection(SectionData {
                    section: g.section,
                    offset: g.offset,
                    total: bytes.len() as u16,
                    bytes: part,
                    crc: crc32(&bytes),
                    config_gen: self.config_gen,
                }))
            }
            Request::Begin(b) => {
                if b.expect_config_gen != self.config_gen {
                    return Err(Error::with_text(Code::ConfigChanged));
                }
                self.staged.clear();
                Ok(Reply::Done { to: id, done: live })
            }
            Request::Put(p) => {
                assert_eq!(p.offset, 0, "one part: these sections are short");
                self.puts.push((p.section, p.bytes.to_vec()));
                self.staged.push((p.section, p.bytes.to_vec()));
                let staged = Some(self.staged.iter().map(|s| s.1.len()).sum::<usize>() as u16);
                Ok(Reply::Done { to: id, done: Done { staged, ..Done::default() } })
            }
            Request::Apply(_) => {
                for (section, bytes) in std::mem::take(&mut self.staged) {
                    let full = match section {
                        SectionRef::Profile(n) => {
                            let p = decode_section::<ProfileRecord>(&bytes)
                                .unwrap()
                                .resolve(Slot::Stored(n), model)
                                .map_err(|e| Error::from_config(&e))?;
                            p.check_presets(SectionId::Profile(n), |s| self.has_preset(s))
                                .map_err(|e| Error::from_config(&e))?;
                            enc(&p.to_record())
                        }
                        SectionRef::LedPreset(n) => {
                            let p = decode_section::<LedPresetRecord>(&bytes)
                                .unwrap()
                                .resolve(n, model)
                                .map_err(|e| Error::from_config(&e))?;
                            enc(&p.to_record())
                        }
                        other => panic!("the scripted pad does not write {other:?}"),
                    };
                    self.ram.insert(section.section_id().unwrap(), full);
                }
                self.config_gen += 1;
                Ok(Reply::Done { to: id, done: Done { config_gen: Some(self.config_gen), ..live } })
            }
            Request::Save(_) => {
                self.flash = self.ram.clone();
                Ok(Reply::Done { to: id, done: live })
            }
            Request::ClearLedPreset(c) => {
                if let Some(fixture) = self.clear {
                    // Answered from a fixture by `control_out`.
                    unreachable!("{fixture}");
                }
                for (s, bytes) in self.ram.iter() {
                    if let SectionId::Profile(n) = s {
                        let p =
                            decode_section::<ProfileRecord>(bytes).unwrap().resolve(Slot::Stored(*n), model).unwrap();
                        p.check_presets(*s, |x| x != c.slot).map_err(|e| Error::from_config(&e))?;
                    }
                }
                self.ram.remove(&SectionId::LedPreset(c.slot));
                self.config_gen += 1;
                Ok(Reply::Done { to: id, done: live })
            }
            other => panic!("the scripted pad does not take {other:?}"),
        }
    }

    fn list_frame(&self) -> Vec<u8> {
        if self.list == Canned::Fixture {
            return frame(Header::reply(0, 0), &proto_fixture("20-list-led-presets.rep.cbor"));
        }
        let mut entries = pad_proto::List::new();
        for (s, bytes) in self.ram.iter() {
            if let SectionId::LedPreset(n) = s {
                let rec: LedPresetRecord = decode_section(bytes).unwrap();
                let name = rec.name.unwrap_or(pad_proto::pad_config::WireText::Ok(Default::default()));
                entries.push(LedPresetEntry { slot: *n, name, hash: crc32(bytes) }).unwrap();
            }
        }
        let mut b = [0u8; MAX_FRAME_LEN];
        let n =
            Reply::ListLedPresets(LedPresetList { entries, next: None }).to_frame(Header::reply(0, 0), &mut b).unwrap();
        b[..n].to_vec()
    }
}

impl Ep0 for Sim {
    fn control_in(&mut self, setup: Setup) -> io::Result<Vec<u8>> {
        match Ep0Op::parse(&setup).expect("a channel request") {
            Ep0Op::Status => {
                let s = StatusReply {
                    mode: Some(pad_proto::InputMode::XInput),
                    profile: 0,
                    flags: if self.ram != self.flash { status_flags::UNSAVED } else { 0 },
                    uptime_ms: 1,
                    config_gen: self.config_gen,
                    profiles_gen: 1,
                    last_result: 0,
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
                Ok(b[..n].to_vec())
            }
            Ep0Op::ListLedPresets(l) => {
                assert_eq!(l.first, 0);
                self.requests.push("ListLedPresets".into());
                Ok(self.list_frame())
            }
            Ep0Op::Collect { seq } => {
                let (s, f) = self.reply.as_ref().expect("a Collect after a Submit");
                assert_eq!(seq, *s);
                Ok(f.clone())
            }
            op => panic!("unexpected {op:?}"),
        }
    }

    fn control_out(&mut self, setup: Setup, data: &[u8]) -> io::Result<()> {
        assert_eq!(Ep0Op::parse(&setup), Some(Ep0Op::Submit));
        let (h, req) = decode_request_frame(data).expect("a request frame");
        assert_eq!(h.token, TOKEN);
        self.requests.push(format!("{req:?}").split(['(', ' ']).next().unwrap().to_string());
        let header = Header::reply(h.token, h.seq);
        if let (Request::ClearLedPreset(_), Some(fixture)) = (&req, self.clear) {
            self.clear_bodies.push(data[HEADER_LEN..].to_vec());
            self.reply = Some((h.seq, frame(header, &proto_fixture(fixture))));
            return Ok(());
        }
        if matches!(req, Request::ClearLedPreset(_)) {
            self.clear_bodies.push(data[HEADER_LEN..].to_vec());
        }
        let reply = self.work(req).unwrap_or_else(Reply::Error);
        let mut b = [0u8; MAX_FRAME_LEN];
        let n = reply.to_frame(header, &mut b).unwrap();
        self.reply = Some((h.seq, b[..n].to_vec()));
        Ok(())
    }

    fn pause(&mut self) {}
}

fn set_profile(sim: Sim, n: u8, e: &[&str]) -> (Sim, Result<profile::SetOutcome, String>, Vec<String>) {
    let mut c = Client::new(sim);
    let mut log = Vec::new();
    let r = profile::set_profile(&mut c, &info(), &mut Seq::new(100), n, &edits(e), SAVE, false, &mut |s| log.push(s));
    (c.dev, r, log)
}

fn put_preset(sim: Sim, n: u8, e: &[&str]) -> (Sim, Result<preset::PutOutcome, String>) {
    let mut c = Client::new(sim);
    let r = preset::put(&mut c, &info(), &mut Seq::new(100), n, &edits(e), SAVE, &mut |_| {});
    (c.dev, r)
}

/// Round 18, R4: the teal rumble colour. The bytes sent are pad-config's
/// golden profile with `{12: [2, 0x40C0B0]}`.
#[test]
fn set_profile_rumble_colour_sends_the_golden_record() {
    let (sim, r, log) = set_profile(Sim::new(), 0, &["rumble_leds=colour"]);
    let out = r.unwrap();
    assert!(out.written);
    assert_eq!(out.saved, Saved::Saved);
    assert_eq!(sim.requests, ["GetSection", "Begin", "Put", "Apply", "Save", "GetSection"]);
    assert_eq!(sim.puts, [(SectionRef::Profile(0), config_fixture("profile-rumble-colour-s16.cbor"))]);
    assert_eq!(out.after.rumble_leds, Some(RumbleLeds::Colour(DEFAULT_RUMBLE_COLOUR)));
    assert_eq!(sim.flash, sim.ram, "saved");
    assert!(log.iter().any(|l| l.contains("saved to flash")), "{log:?}");

    // Read back as `get profile` shows it: set, the default `dim`.
    let (board, model) = s16();
    let lines = profile::lines(&out.after, 0, board, model).unwrap();
    let l = lines.iter().find(|l| l.field == "rumble_leds").unwrap();
    assert_eq!((l.value.as_str(), l.set.as_deref()), ("colour:#40C0B0", Some("dim")));

    // Off, then back to the default: the field is gone from the record.
    let (sim, r, _) = set_profile(sim, 0, &["rumble_leds=off"]);
    assert_eq!(r.unwrap().after.rumble_leds, Some(RumbleLeds::Off));
    let (sim, r, _) = set_profile(sim, 0, &["rumble_leds=default"]);
    r.unwrap();
    assert_eq!(sim.profile(0).rumble_leds, None, "dim is the default: not in the full record");
}

/// Round 18, L8: a profile names custom preset 0. The bytes sent are
/// pad-config's golden `profile-leds-s16`.
#[test]
fn set_profile_leds_to_a_custom_preset_sends_the_golden_record() {
    let (sim, r, _) = set_profile(Sim::new().with_preset(0), 0, &["leds=custom:0"]);
    r.unwrap();
    assert_eq!(sim.puts, [(SectionRef::Profile(0), config_fixture("profile-leds-s16.cbor"))]);
    assert_eq!(sim.profile(0).leds, Some(LedRef::Custom(0)));
}

#[test]
fn set_profile_leds_to_an_effect_and_back() {
    let (sim, r, _) = set_profile(Sim::new(), 0, &["leds=Four Colours"]);
    assert_eq!(r.unwrap().after.leds, Some(LedRef::Builtin(LedEffect::FourColours)));
    let (sim, r, _) = set_profile(sim, 0, &["leds=default"]);
    r.unwrap();
    assert_eq!(sim.profile(0).leds, None);
    // The same value again: nothing to write, the save still runs.
    let (sim, r, log) = set_profile(sim, 0, &["leds=default"]);
    assert!(!r.unwrap().written);
    assert_eq!(sim.requests[12..], ["GetSection", "Save", "GetSection"], "the third command");
    assert!(log.iter().any(|l| l.contains("nothing to write")), "{log:?}");
}

#[test]
fn set_profile_on_an_empty_slot_sends_nothing() {
    let (sim, r, _) = set_profile(Sim::new(), 3, &["leds=rainbow"]);
    let e = r.unwrap_err();
    assert!(e.contains("slot 3 holds no profile") && e.contains("profile 4 on the screen"), "{e}");
    assert!(e.contains("--new"), "{e}");
    assert_eq!(sim.requests, ["GetSection"]);
}

/// `--new`: an empty slot gets the factory profile with the edits.
#[test]
fn set_profile_new_fills_an_empty_slot() {
    let (_, model) = s16();
    let mut c = Client::new(Sim::new());
    let mut log = Vec::new();
    let r =
        profile::set_profile(&mut c, &info(), &mut Seq::new(1), 3, &edits(&["leds=rainbow"]), SAVE, true, &mut |s| {
            log.push(s)
        });
    let out = r.unwrap();
    assert!(out.created && out.written);
    assert_eq!(c.dev.requests, ["GetSection", "Begin", "Put", "Apply", "Save", "GetSection"]);
    let want =
        pad_proto::pad_config::Profile { leds: Some(LedRef::Builtin(LedEffect::Rainbow)), ..factory_default(model) };
    assert_eq!(c.dev.puts, [(SectionRef::Profile(3), enc(&want.to_record()))]);
    assert_eq!(c.dev.profile(3).leds, Some(LedRef::Builtin(LedEffect::Rainbow)));
    assert!(log.iter().any(|l| l.contains("--new")), "{log:?}");
    // The factory profile alone (`leds=default`) is a write too.
    let r =
        profile::set_profile(&mut c, &info(), &mut Seq::new(20), 4, &edits(&["leds=default"]), SAVE, true, &mut |_| {});
    assert!(r.unwrap().written);
}

#[test]
fn set_profile_bad_edits_send_nothing() {
    for bad in ["leds=nope", "rumble_leds=loud", "socd=off", "leds=custom:16"] {
        let (sim, r, _) = set_profile(Sim::new(), 0, &[bad]);
        assert!(r.is_err(), "{bad}");
        assert!(sim.requests.is_empty(), "{bad}: {:?}", sim.requests);
    }
}

/// The pad refuses a profile that names an empty preset slot (`216`):
/// the error says what to do, and nothing is saved.
#[test]
fn set_profile_leds_to_an_empty_preset_is_refused() {
    let (sim, r, _) = set_profile(Sim::new(), 0, &["leds=custom:5"]);
    let e = r.unwrap_err();
    assert!(e.contains("216") && e.contains("profile[0].leds") && e.contains("padctl preset put"), "{e}");
    assert_eq!(sim.requests, ["GetSection", "Begin", "Put", "Apply"]);
    assert_eq!(sim.profile(0).leds, None);
}

#[test]
fn get_profile_shows_every_field() {
    let (board, model) = s16();
    let mut c = Client::new(Sim::new());
    let (rec, config_gen) = profile::read(&mut c, &info(), &mut Seq::new(1), 0).unwrap();
    assert_eq!(config_gen, 7);
    let lines = profile::lines(&rec.unwrap(), 0, board, model).unwrap();
    let fields: Vec<_> = lines.iter().map(|l| l.field).collect();
    assert_eq!(
        fields,
        [
            "map",
            "socd",
            "dpad_mode",
            "four_way",
            "invert_x",
            "invert_y",
            "fn_tap",
            "shift",
            "mode",
            "leds",
            "turbo",
            "rumble_leds"
        ]
    );
    assert!(lines.iter().all(|l| l.set.is_none()), "the factory profile: {lines:?}");
    let t = global::show(&lines);
    assert!(t.contains("global fallback") && t.contains("dim") && t.contains("turbo"), "{t}");
    // An empty slot reads as None.
    let (rec, _) = profile::read(&mut c, &info(), &mut Seq::new(9), 5).unwrap();
    assert_eq!(rec, None);
}

/// The golden preset of pad-config (`led-preset-s16`), written with
/// `preset put` on an empty slot.
#[test]
fn preset_put_sends_the_golden_preset() {
    let e = [
        "name=Arcade",
        "effect=static",
        "speed=50",
        "pressed=#FFFFFF",
        "colours=b1:#0000FF,b2:#FF0000,b3:#00FF00,b4:#FFFF00,r1:#FF00FF,l1:#00FFFF",
    ];
    let (sim, r) = put_preset(Sim::new(), 2, &e);
    let out = r.unwrap();
    assert_eq!(out.before, None);
    assert!(out.written);
    assert_eq!(sim.requests, ["GetSection", "Begin", "Put", "Apply", "Save", "GetSection"]);
    assert_eq!(sim.puts, [(SectionRef::LedPreset(2), config_fixture("led-preset-s16.cbor"))]);
    assert_eq!(out.after.name.as_str(), "Arcade");
    assert_eq!(sim.flash, sim.ram);
}

#[test]
fn preset_put_changes_only_the_fields_given() {
    let (_, model) = s16();
    let (sim, r) = put_preset(Sim::new().with_preset(3), 3, &["effect=rainbow", "speed=80"]);
    let out = r.unwrap();
    let before = out.before.unwrap();
    assert_eq!((out.after.effect, out.after.speed), (LedEffect::Rainbow, 80));
    assert_eq!(out.after.colours, before.colours, "the colours kept");
    assert_eq!(out.after.name, before.name);
    // Every key one colour.
    let (_, r) = put_preset(sim, 3, &["colours=all:#202020"]);
    let out = r.unwrap();
    assert_eq!(out.after.colours.len(), model.keys.len());
    assert!(out.after.colours.iter().all(|(_, c)| *c == Rgb(0x20_2020)));
}

#[test]
fn preset_put_out_of_range_sends_nothing_but_the_read() {
    let (sim, r) = put_preset(Sim::new(), 0, &["speed=101"]);
    let e = r.unwrap_err();
    assert!(e.contains("not sent") && e.contains("speed"), "{e}");
    assert_eq!(sim.requests, ["GetSection"]);
    let (sim, r) = put_preset(Sim::new(), 0, &["colours=x9:#FF0000"]);
    assert!(r.is_err());
    assert!(sim.requests.is_empty());
}

#[test]
fn preset_list_reads_the_fixture() {
    let mut sim = Sim::new();
    sim.list = Canned::Fixture;
    let mut c = Client::new(sim);
    let l = c.list_led_presets(&info(), 0).unwrap();
    let t = preset::show_list(&l);
    assert!(t.contains("slot  3  Arcade") && t.contains("slot  9  (no name)"), "{t}");
    assert!(t.contains("hash 0x20000009"), "{t}");
    let mut c = Client::new(Sim::new());
    assert_eq!(preset::show_list(&c.list_led_presets(&info(), 0).unwrap()), "no custom presets\n");
}

/// `preset clear 3`: the request is pad-proto's golden
/// `19-clear-led-preset`, then the save.
#[test]
fn preset_clear_sends_the_golden_request_then_saves() {
    let mut sim = Sim::new().with_preset(3);
    sim.clear = Some("19-clear-led-preset.rep.cbor");
    let mut c = Client::new(sim);
    let mut log = Vec::new();
    let saved = preset::clear(&mut c, &info(), &mut Seq::new(1), 3, SAVE, &mut |s| log.push(s)).unwrap();
    assert_eq!(saved, Saved::Saved);
    assert_eq!(c.dev.requests, ["ListLedPresets", "ClearLedPreset", "Save"]);
    assert_eq!(c.dev.clear_bodies, [proto_fixture("19-clear-led-preset.req.cbor")]);
    assert!(log.iter().any(|l| l.contains("cleared")), "{log:?}");
}

/// A slot still in use: pad-proto's golden refusal (`216` at
/// `profile[1].leds`). The error names the field and what to do; no save.
#[test]
fn preset_clear_of_a_slot_in_use_is_refused_clearly() {
    let mut sim = Sim::new().with_preset(3);
    sim.clear = Some("00-error-preset-in-use.rep.cbor");
    let mut c = Client::new(sim);
    let e = preset::clear(&mut c, &info(), &mut Seq::new(1), 3, SAVE, &mut |_| {}).unwrap_err();
    assert!(e.contains("216") && e.contains("profile[1].leds"), "{e}");
    assert!(e.contains("padctl set profile N leds="), "{e}");
    assert_eq!(c.dev.requests, ["ListLedPresets", "ClearLedPreset"], "no Save");
}

/// The same refusal from the scripted pad's own check, end to end: the
/// profile names the slot, then names an effect, then the clear works.
#[test]
fn preset_clear_after_the_profile_lets_go() {
    let (sim, r, _) = set_profile(Sim::new().with_preset(1), 0, &["leds=custom:1"]);
    r.unwrap();
    let mut c = Client::new(sim);
    let e = preset::clear(&mut c, &info(), &mut Seq::new(1), 1, SAVE, &mut |_| {}).unwrap_err();
    assert!(e.contains("216") && e.contains("profile[0].leds"), "{e}");
    let (sim, r, _) = set_profile(c.dev, 0, &["leds=rainbow"]);
    r.unwrap();
    let mut c = Client::new(sim);
    preset::clear(&mut c, &info(), &mut Seq::new(1), 1, SAVE, &mut |_| {}).unwrap();
    assert!(!c.dev.has_preset(1));
    assert_eq!(c.dev.flash, c.dev.ram);
    // An empty slot: nothing to clear, no request.
    let e = preset::clear(&mut c, &info(), &mut Seq::new(1), 1, SAVE, &mut |_| {}).unwrap_err();
    assert!(e.contains("empty"), "{e}");
}

#[test]
fn global_leds_and_fallback() {
    let mut r = pad_proto::pad_config::GlobalRecord::default();
    global::set(&mut r, "leds=from-profile").unwrap();
    global::set(&mut r, "led_fallback=custom:2").unwrap();
    assert_eq!((r.leds, r.led_fallback), (Some(LedSetting::FromProfile), Some(LedRef::Custom(2))));
    global::set(&mut r, "leds=default").unwrap();
    assert_eq!(r.leds, None);
    assert!(global::set(&mut r, "led_fallback=from-profile").is_err(), "the fallback is an effect or a preset");
}
