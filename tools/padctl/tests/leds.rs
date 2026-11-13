//! `get profile`, `set profile` and `preset list|get|put|clear` (M3
//! round 18): the value parsing, and the flows on a scripted EP0 pad
//! that keeps the profile and preset sections in "RAM" and "flash" as
//! the firmware does (`GetSection` gives the full record, an empty slot
//! total 0; `Apply` resolves and checks the preset slots; `Save` copies
//! RAM to flash).
//!
//! The bytes padctl sends are checked against padii-config's and
//! padii-proto's golden fixtures, not against padctl's own encoding.

#![allow(clippy::result_large_err, reason = "the scripted pad answers with the wire's `Error`, as the firmware does")]

use padctl::global::{self, Saved, SetOptions};
use padctl::{leds, preset, profile};
use padii_boards::haute42_cosmox::keys;
use padii_boards::{Board, Model};
use padii_client::*;
use padii_proto::ep0::{Ep0Op, Setup};
use padii_proto::frame::{HEADER_LEN, Header, MAX_FRAME_LEN};
use padii_proto::msg::*;
use padii_proto::padii_config::{
    BlinkBy, ColourSet, DpadModeCode, EffectChoice, EffectSpeed, LedColours, LedEffect, LedPresetRecord, OldLedRef,
    OldLedSetting, ProfileMetaRecord, ProfileRecord, Rgb, Rumble, RumbleColour, RumbleEffect, RumbleLeds, SectionId,
    Slot, SocdCode, SolidColour, decode_section, encode_section, factory_default,
};
use padii_proto::session::Seq;
use padii_proto::{Code, Error, Reply, Request, StatusReply, crc32, decode_request_frame};

use std::path::PathBuf;

const TOKEN: u32 = 0x1357_9BDF;
const SAVE: SetOptions = SetOptions { save: true, force: false };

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

fn read_fixture(dir: &str, name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates").join(dir).join("tests/fixtures").join(name);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// padii-config's golden section bytes.
fn config_fixture(name: &str) -> Vec<u8> {
    read_fixture("padii-config", name)
}

/// padii-proto's golden message bytes (no frame header).
fn proto_fixture(name: &str) -> Vec<u8> {
    read_fixture("padii-proto", name)
}

fn frame(header: Header, message: &[u8]) -> Vec<u8> {
    let mut f = header.to_bytes().to_vec();
    f.extend_from_slice(message);
    f
}

fn enc<R: padii_proto::padii_config::Record>(rec: &R) -> Vec<u8> {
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
        ("RIP_PLE", LedEffect::Ripple),
        ("4", LedEffect::Ripple),
        ("0", LedEffect::Pressed),
    ] {
        assert_eq!(leds::effect(text), Ok(want), "{text}");
    }
    for bad in ["", "rainbows", "5", "99", "custom:1"] {
        assert!(leds::effect(bad).is_err(), "{bad}");
    }
    // A colour set is colours, not an effect (round 18).
    let e = leds::effect("four-colours").unwrap_err();
    assert!(e.contains("a colour set"), "{e}");
    // Every effect's own name reads back as itself.
    for e in LedEffect::ALL {
        assert_eq!(leds::effect(e.name()), Ok(e));
        assert_eq!(leds::effect(&e.code().to_string()), Ok(e));
    }
    // The speed after a colon; 50 if not given.
    assert_eq!(leds::effect_speed("chase:80"), Ok(EffectSpeed { effect: LedEffect::Chase, speed: 80 }));
    assert_eq!(leds::effect_speed("ripple"), Ok(EffectSpeed::new(LedEffect::Ripple)));
    assert!(leds::effect_speed("chase:fast").is_err());
    assert_eq!(leds::show_effect(EffectSpeed { effect: LedEffect::Chase, speed: 80 }), "chase:80");
    assert_eq!(leds::show_choice(EffectChoice::OfPreset(4)), "custom:4 (the preset's old effect)");
}

#[test]
fn colours_sets_and_slots() {
    assert_eq!(leds::colours("custom:3"), Ok(LedColours::Custom(3)));
    assert_eq!(leds::colours("Custom: 15"), Ok(LedColours::Custom(15)));
    assert_eq!(leds::colours("default-colours"), Ok(LedColours::Default));
    for (text, want) in [
        ("four-colours", ColourSet::FourColours),
        ("Four Colours", ColourSet::FourColours),
        ("FOUR_COLOURS", ColourSet::FourColours),
        ("18", ColourSet::Lavender),
        ("clear-purple", ColourSet::ClearPurple),
        ("jewels", ColourSet::Jewels),
        ("arcade-four", ColourSet::ArcadeFour),
        ("Red Trio", ColourSet::RedTrio),
        ("32", ColourSet::VioletSix),
        ("pastels", ColourSet::Pastels),
    ] {
        assert_eq!(leds::colours(text), Ok(LedColours::Set(want)), "{text}");
    }
    // Black Six (31) is retired: neither its name nor its code reads.
    for bad in ["custom:16", "custom:x", "rainbow", "2", "default", "", "black-six", "31"] {
        assert!(leds::colours(bad).is_err(), "{bad}");
    }
    for s in ColourSet::ALL {
        assert_eq!(leds::colours(&leds::show_colours(LedColours::Set(s))), Ok(LedColours::Set(s)));
    }
    assert_eq!(leds::show_colours(LedColours::Set(ColourSet::FourColours)), "four-colours");
    assert_eq!(leds::show_colours(LedColours::Custom(4)), "custom:4");
    assert_eq!(leds::show_colours(LedColours::Default), "default-colours");
}

#[test]
fn colours_and_rumble() {
    for t in ["#40C0B0", "0x40c0b0", "40C0B0", " #40c0b0 "] {
        assert_eq!(leds::rgb(t), Ok(Rgb(0x40_C0B0)), "{t}");
    }
    for bad in ["#40C0B", "#40C0B0FF", "red", "#GGGGGG", ""] {
        assert!(leds::rgb(bad).is_err(), "{bad}");
    }
    // The rumble effects and colours by key (2026-10-29), case ignored, or
    // by code; shown as `set` takes them.
    for e in RumbleEffect::ALL {
        assert_eq!(leds::rumble_effect(e.key()), Ok(e.code()));
        assert_eq!(leds::rumble_effect(&e.key().to_uppercase()), Ok(e.code()));
        assert_eq!(leds::show_rumble_effect(e.code()), e.key());
    }
    assert_eq!(leds::rumble_effect("10"), Ok(RumbleEffect::GlacierMelt.code()));
    assert_eq!(leds::rumble_effect("200"), Ok(200), "a newer firmware's code goes as it is");
    assert!(leds::show_rumble_effect(200).starts_with("200"));
    for c in SolidColour::ALL {
        assert_eq!(leds::rumble_colour(c.key()), Ok(RumbleColour::Solid(c.code())));
        assert_eq!(leds::show_rumble_colour(RumbleColour::Solid(c.code())), c.key());
    }
    assert_eq!(leds::rumble_colour("own"), Ok(RumbleColour::Own));
    assert_eq!(leds::rumble_colour("#102030"), Ok(RumbleColour::Exact(Rgb(0x10_2030))));
    assert_eq!(leds::rumble_colour("4"), Ok(RumbleColour::Solid(4)));
    assert_eq!(leds::show_rumble_colour(RumbleColour::Exact(Rgb(0x10_2030))), "#102030");
    assert_eq!(leds::show_rumble_colour(RumbleColour::Own), "own");
    for bad in ["bright", "blink-off", "fast:ripple", "", "300"] {
        assert!(leds::rumble_effect(bad).is_err(), "{bad}");
    }
    for bad in ["lavender", "#1020", "", "300"] {
        assert!(leds::rumble_colour(bad).is_err(), "{bad}");
    }
    assert_eq!(leds::blink_by("Rate"), Ok(BlinkBy::Rate));
    assert_eq!(leds::show_blink_by(BlinkBy::Depth), "depth");
}

/// `padctl choices`: the kind by name or code; each entry on a line with
/// its code, key, name and what the pad says of it.
#[test]
fn the_choice_lists() {
    assert_eq!(leds::choice_kind("rumble-effects"), Ok(0));
    assert_eq!(leds::choice_kind("Rumble_Colours"), Ok(1));
    assert_eq!(leds::choice_kind("7"), Ok(7));
    assert!(leds::choice_kind("leds").is_err());
    let all = |kind| {
        let mut out = Vec::new();
        let mut first = 0;
        loop {
            let l = padii_proto::choices::list(ListChoices { kind, first });
            out.extend(l.entries.iter().cloned());
            match l.next {
                Some(n) => first = n,
                None => return out,
            }
        }
    };
    let text = leds::show_choices(&all(0));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 11);
    assert!(lines[3].contains("blink") && lines[3].contains("uses colour blink_by speed"), "{}", lines[3]);
    assert!(lines[8].contains("lightning") && lines[8].contains("own colour white"), "{}", lines[8]);
    assert!(lines[0].contains("uses nothing"), "{}", lines[0]);
    let text = leds::show_choices(&all(1));
    assert!(text.lines().next().unwrap().contains("teal") && text.contains("#40C0B0"), "{text}");
    assert_eq!(leds::show_choices(&[]), "none (the pad does not have this kind)\n");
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
    profile::set(&mut r, "led_effect=rainbow").unwrap();
    profile::set(&mut r, "led_colours=lavender").unwrap();
    profile::set(&mut r, "rumble_colour=#FF8000").unwrap();
    assert_eq!(r.led_effect, Some(EffectSpeed::new(LedEffect::Rainbow)));
    assert_eq!(r.led_colours, Some(LedColours::Set(ColourSet::Lavender)));
    // One part each: the other parts stay.
    let exact = RumbleColour::Exact(Rgb(0xFF_8000));
    assert_eq!(r.rumble, Some(Rumble { colour: exact, ..Rumble::DEFAULT }.to_record()));
    profile::set(&mut r, "rumble_effect=fire").unwrap();
    profile::set(&mut r, "rumble_blink_by=depth").unwrap();
    let fire = Rumble { effect: RumbleEffect::Fire.code(), colour: exact, blink_by: BlinkBy::Depth };
    assert_eq!(r.rumble, Some(fire.to_record()));
    profile::set(&mut r, "rumble_colour=default").unwrap();
    assert_eq!(r.rumble, Some(Rumble { colour: RumbleColour::Own, ..fire }.to_record()));
    profile::set(&mut r, "led_effect=default").unwrap();
    profile::set(&mut r, "led_colours=default").unwrap();
    profile::set(&mut r, "rumble_effect=default").unwrap();
    profile::set(&mut r, "rumble_blink_by=default").unwrap();
    assert_eq!((r.led_effect, r.led_colours, r.rumble), (None, None, None), "all default: no field");
    // An old field 12 (an older firmware's record) goes to field 16; its
    // teal is the solid Teal (FIELDS.md, the mapping).
    r.rumble_leds = Some(RumbleLeds::BlinkColour(BlinkBy::Rate, Rgb(0x40_C0B0)));
    profile::set(&mut r, "rumble_effect=blink-dim").unwrap();
    let want = Rumble {
        effect: RumbleEffect::BlinkDim.code(),
        colour: RumbleColour::Solid(SolidColour::Teal.code()),
        blink_by: BlinkBy::Rate,
    };
    assert_eq!((r.rumble_leds, r.rumble), (None, Some(want.to_record())));
    r.rumble = None;
    profile::set(&mut r, "rumble_speed=80").unwrap();
    assert_eq!(r.rumble_speed, Some(80));
    profile::set(&mut r, "rumble_speed=0").unwrap();
    assert_eq!(r.rumble_speed, Some(0));
    profile::set(&mut r, "rumble_speed=default").unwrap();
    assert_eq!(r.rumble_speed, None);
    for bad in [
        "socd=neutrals",
        "leds=rainbow",
        "led_effect",
        "led_effect=nope",
        "led_colours=rainbow",
        "rumble_leds=dim",
        "rumble_effect=loud",
        "rumble_colour=lavender",
        "rumble_blink_by=fast",
        "rumble_speed=101",
        "rumble_speed=fast",
    ] {
        assert!(profile::set(&mut r, bad).is_err(), "{bad}");
    }
    assert!(profile::check_edits(&[]).is_err());
}

/// A record from before round 18 names a preset's old effect in the old
/// field: an effect edit drops it and keeps its colours; clearing the
/// colours alone is refused.
#[test]
fn an_old_preset_field_and_the_edits() {
    let old = ProfileRecord { leds: Some(OldLedRef::Custom(2)), ..ProfileRecord::default() };
    let mut r = old.clone();
    profile::set(&mut r, "led_effect=chase").unwrap();
    assert_eq!((r.leds, r.led_colours), (None, Some(LedColours::Custom(2))));
    let mut r = old.clone();
    let e = profile::set(&mut r, "led_colours=default").unwrap_err();
    assert!(e.contains("set led_effect first"), "{e}");
    profile::set(&mut r, "led_colours=jewels").unwrap();
    assert_eq!((r.leds, r.led_colours), (old.leds, Some(LedColours::Set(ColourSet::Jewels))));

    let mut g = padii_proto::padii_config::GlobalRecord {
        leds: Some(OldLedSetting::Custom(1)),
        led_fallback: Some(OldLedRef::Custom(1)),
        ..Default::default()
    };
    global::set(&mut g, "led_effect=from-profile").unwrap();
    assert_eq!((g.leds, g.led_effect, g.led_colours), (None, None, Some(LedColours::Custom(1))));
    assert!(global::set(&mut g, "colours_fallback=default").is_err());
    global::set(&mut g, "effect_fallback=static").unwrap();
    assert_eq!((g.led_fallback, g.colours_fallback), (None, Some(LedColours::Custom(1))));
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
    // Round 18: colours only; an old effect can be dropped.
    let mut r = LedPresetRecord { effect: Some(LedEffect::Chase), speed: Some(80), ..Default::default() };
    preset::set(&mut r, "effect=default", board, model).unwrap();
    assert_eq!((r.effect, r.speed), (None, None));
    for bad in [
        "effect=chase",
        "speed=50",
        "colours=b1",
        "colours=x9:#FF0000",
        "colours=b1:red",
        "name=a-name-longer-than-16",
        "brightness=5",
    ] {
        assert!(preset::set(&mut LedPresetRecord::default(), bad, board, model).is_err(), "{bad}");
    }
    let e = preset::set(&mut LedPresetRecord::default(), "effect=chase", board, model).unwrap_err();
    assert!(e.contains("led_effect"), "{e}");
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
    /// padii-proto's fixture (`20-list-led-presets`, `19-clear-led-preset`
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

    fn meta(&self, n: u8) -> Option<ProfileMetaRecord> {
        self.ram.get(&SectionId::ProfileMeta(n)).map(|b| decode_section(b).unwrap())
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
                        // The full record replaces the old one (pad-rp's
                        // `apply_sections`).
                        SectionRef::ProfileMeta(n) => {
                            let m = decode_section::<ProfileMetaRecord>(&bytes)
                                .unwrap()
                                .resolve(n)
                                .map_err(|e| Error::from_config(&e))?;
                            enc(&m.to_record())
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
        let mut entries = padii_proto::List::new();
        for (s, bytes) in self.ram.iter() {
            if let SectionId::LedPreset(n) = s {
                let rec: LedPresetRecord = decode_section(bytes).unwrap();
                let name = rec.name.unwrap_or(padii_proto::padii_config::WireText::Ok(Default::default()));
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
    fn control_in(&mut self, setup: Setup) -> Result<Vec<u8>, TransportError> {
        match Ep0Op::parse(&setup).expect("a channel request") {
            Ep0Op::Status => {
                let s = StatusReply {
                    mode: Some(padii_proto::InputMode::XInput),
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

    fn control_out(&mut self, setup: Setup, data: &[u8]) -> Result<(), TransportError> {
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

/// 2026-10-29: Lightning in red at speed 80. The bytes sent are
/// padii-config's golden `profile-rumble-split-s16` (`{15: 80, 16: {0: 8,
/// 1: 2}}`).
#[test]
fn set_profile_rumble_sends_the_golden_record() {
    let edits = ["rumble_effect=lightning", "rumble_colour=red", "rumble_speed=80"];
    let (sim, r, log) = set_profile(Sim::new(), 0, &edits);
    let out = r.unwrap();
    assert!(out.written);
    assert_eq!(out.saved, Saved::Saved);
    assert_eq!(sim.requests, ["GetSection", "Begin", "Put", "Apply", "Save", "GetSection"]);
    assert_eq!(sim.puts, [(SectionRef::Profile(0), config_fixture("profile-rumble-split-s16.cbor"))]);
    let want = Rumble { colour: RumbleColour::Solid(SolidColour::Red.code()), ..Rumble::of(RumbleEffect::Lightning) };
    assert_eq!(out.after.rumble, Some(want.to_record()));
    assert_eq!(sim.flash, sim.ram, "saved");
    assert!(log.iter().any(|l| l.contains("saved to flash")), "{log:?}");

    // Read back as `get profile` shows it: set, with the defaults.
    let (board, model) = s16();
    let lines = profile::lines(&out.after, 0, board, model).unwrap();
    let line = |f: &str| {
        let l = lines.iter().find(|l| l.field == f).unwrap();
        (l.value.clone(), l.set.clone())
    };
    assert_eq!(line("rumble_effect"), ("lightning".into(), Some("blink".into())));
    assert_eq!(line("rumble_colour"), ("red".into(), Some("own".into())));
    assert_eq!(line("rumble_blink_by"), ("both".into(), None));

    // Back to the defaults: the field is gone from the record.
    let (sim, r, _) = set_profile(sim, 0, &["rumble_effect=default", "rumble_colour=default"]);
    r.unwrap();
    assert_eq!(sim.profile(0).rumble, None, "the default blink is not in the full record");
}

/// 2026-11-13: the merge's five fields. The bytes sent are padii-config's
/// golden `profile-added-s16` (fields 20 to 24 by hand from RFC 8949).
#[test]
fn set_profile_merge_sends_the_golden_record() {
    let edits =
        ["added_buttons=false", "added_sticks=swap", "added_dead_zone=25", "added_gyro=false", "added_rumble=false"];
    let (sim, r, _) = set_profile(Sim::new(), 0, &edits);
    let out = r.unwrap();
    assert_eq!(sim.puts, [(SectionRef::Profile(0), config_fixture("profile-added-s16.cbor"))]);
    let (board, model) = s16();
    let lines = profile::lines(&out.after, 0, board, model).unwrap();
    let line = |f: &str| {
        let l = lines.iter().find(|l| l.field == f).unwrap();
        (l.value.clone(), l.set.clone())
    };
    assert_eq!(line("added_sticks"), ("swap".into(), Some("on".into())));
    assert_eq!(line("added_dead_zone"), ("25 %".into(), Some("10 %".into())));
    assert_eq!(line("added_rumble"), ("false".into(), Some("true".into())));
    // Refused before anything goes to the pad.
    let mut rec = padii_proto::padii_config::ProfileRecord::default();
    assert!(profile::set(&mut rec, "added_dead_zone=51").is_err());
    assert!(profile::set(&mut rec, "added_sticks=left").is_err());
    profile::set(&mut rec, "added_dead_zone=0%").unwrap();
    assert_eq!(rec.added_dead_zone, Some(0));
    profile::set(&mut rec, "added_dead_zone=default").unwrap();
    assert_eq!(rec.added_dead_zone, None);
}

/// 2026-10-29: a profile's own key colours (field 17) in padctl's text
/// form. The bytes sent are padii-config's golden
/// `profile-key-colours-s16` (bytes by hand from the CDDL).
#[test]
fn set_profile_key_colours_sends_the_golden_record() {
    let text = "default:#203040/0,#FFFFFF/-1;b1:#FF2020,-/-2;b2:off";
    let (sim, r, _) = set_profile(Sim::new(), 0, &[&format!("key_colours={text}")]);
    let out = r.unwrap();
    assert_eq!(sim.puts, [(SectionRef::Profile(0), config_fixture("profile-key-colours-s16.cbor"))]);
    let (board, model) = s16();
    let lines = profile::lines(&out.after, 0, board, model).unwrap();
    let l = lines.iter().find(|l| l.field == "key_colours").unwrap();
    assert_eq!((l.value.as_str(), l.set.as_deref()), (text, Some("not set")));
    // `default` clears the field.
    let (sim, r, _) = set_profile(sim, 0, &["key_colours=default"]);
    r.unwrap();
    assert_eq!(sim.profile(0).key_colours, None);
    // A step out of range sends nothing.
    let (sim, r, _) = set_profile(Sim::new(), 0, &["key_colours=b1:#FF2020/4"]);
    assert!(r.unwrap_err().contains("-3 to 3"));
    assert!(sim.requests.is_empty());
}

/// A record from an older firmware with the old field 12 (padii-config's
/// golden `profile-rumble-blink-s16`, `{12: [5, 0, 0x40C0B0]}`): `get
/// profile` shows it mapped (a blink in teal); an edit writes field 16.
#[test]
fn an_old_rumble_field_is_shown_and_mapped() {
    let mut sim = Sim::new();
    sim.ram.insert(SectionId::Profile(0), config_fixture("profile-rumble-blink-s16.cbor"));
    sim.flash = sim.ram.clone();
    let (board, model) = s16();
    let old = sim.profile(0);
    let lines = profile::lines(&old, 0, board, model).unwrap();
    let value = |f: &str| lines.iter().find(|l| l.field == f).unwrap().value.clone();
    assert_eq!((value("rumble_effect"), value("rumble_colour")), ("blink".into(), "teal".into()));
    let (sim, r, _) = set_profile(sim, 0, &["rumble_blink_by=rate"]);
    r.unwrap();
    let want =
        Rumble { colour: RumbleColour::Solid(SolidColour::Teal.code()), blink_by: BlinkBy::Rate, ..Rumble::DEFAULT };
    let p = sim.profile(0);
    assert_eq!((p.rumble_leds, p.rumble), (None, Some(want.to_record())));
}

/// Round 18, L8: a profile takes the colours of custom preset 0. The
/// bytes sent are padii-config's golden `profile-colours-custom-s16`.
#[test]
fn set_profile_colours_to_a_custom_preset_sends_the_golden_record() {
    let (sim, r, _) = set_profile(Sim::new().with_preset(0), 0, &["led_colours=custom:0"]);
    r.unwrap();
    assert_eq!(sim.puts, [(SectionRef::Profile(0), config_fixture("profile-colours-custom-s16.cbor"))]);
    assert_eq!(sim.profile(0).led_colours, Some(LedColours::Custom(0)));
}

/// Chase at 80 % with Lavender: padii-config's golden
/// `profile-leds-split-s16`.
#[test]
fn set_profile_effect_and_colours_send_the_golden_record() {
    let (sim, r, _) = set_profile(Sim::new(), 0, &["led_effect=chase:80", "led_colours=lavender"]);
    let out = r.unwrap();
    assert_eq!(sim.puts, [(SectionRef::Profile(0), config_fixture("profile-leds-split-s16.cbor"))]);
    let (board, model) = s16();
    let lines = profile::lines(&out.after, 0, board, model).unwrap();
    let value = |f| lines.iter().find(|l| l.field == f).unwrap().value.clone();
    assert_eq!((value("led_effect"), value("led_colours")), ("chase:80".into(), "lavender".into()));
}

/// A profile saved before round 18 with a preset in the old field
/// (padii-config's golden `profile-leds-s16`, `{10: [1, 0]}`): `get
/// profile` shows the preset's colours and its old effect; an effect
/// edit keeps the colours.
#[test]
fn set_profile_over_an_old_preset_field() {
    let mut sim = Sim::new().with_preset(0);
    sim.ram.insert(SectionId::Profile(0), config_fixture("profile-leds-s16.cbor"));
    let (board, model) = s16();
    let mut c = Client::new(sim);
    let (rec, _) = profile::read(&mut c, &info(), &mut Seq::new(1), 0).unwrap();
    let lines = profile::lines(&rec.unwrap(), 0, board, model).unwrap();
    let value = |f| lines.iter().find(|l| l.field == f).unwrap().value.clone();
    assert_eq!(value("led_effect"), "custom:0 (the preset's old effect)");
    assert_eq!(value("led_colours"), "custom:0");
    let (sim, r, _) = set_profile(c.dev, 0, &["led_effect=ripple"]);
    r.unwrap();
    let p = sim.profile(0);
    assert_eq!(
        (p.leds, p.led_effect, p.led_colours),
        (None, Some(EffectSpeed::new(LedEffect::Ripple)), Some(LedColours::Custom(0)))
    );
}

/// The owner's case (2026-11-11): the D-pad as the left stick for one
/// profile. The pad stores it, and `get profile` shows it as set.
#[test]
fn set_profile_dpad_mode_to_the_left_stick_and_back() {
    let (sim, r, _) = set_profile(Sim::new(), 0, &["dpad_mode=left-stick", "socd=neutral"]);
    let out = r.unwrap();
    assert!(out.written);
    let p = sim.profile(0);
    assert_eq!((p.dpad_mode, p.socd), (Some(DpadModeCode::LeftStick), Some(SocdCode::Neutral)));
    let (board, model) = s16();
    let lines = profile::lines(&out.after, 0, board, model).unwrap();
    let line = |f| lines.iter().find(|l| l.field == f).unwrap().clone();
    assert_eq!((line("dpad_mode").value, line("dpad_mode").set), ("left-stick".into(), Some("digital".into())));
    let (sim, r, _) = set_profile(sim, 0, &["dpad_mode=default", "socd=default"]);
    let out = r.unwrap();
    // The pad gives the full record: the factory values, not set.
    let p = sim.profile(0);
    assert_eq!((p.dpad_mode, p.socd), (Some(DpadModeCode::Digital), Some(SocdCode::LastWins)));
    let lines = profile::lines(&out.after, 0, board, model).unwrap();
    let line = |f| lines.iter().find(|l| l.field == f).unwrap().clone();
    assert_eq!((line("dpad_mode").value, line("dpad_mode").set), ("digital".into(), None));
}

#[test]
fn set_profile_leds_to_an_effect_and_back() {
    let (sim, r, _) = set_profile(Sim::new(), 0, &["led_effect=static"]);
    assert_eq!(r.unwrap().after.led_effect, Some(EffectSpeed::new(LedEffect::Static)));
    let (sim, r, _) = set_profile(sim, 0, &["led_effect=default"]);
    r.unwrap();
    assert_eq!(sim.profile(0).led_effect, None);
    // The same value again: nothing to write, the save still runs.
    let (sim, r, log) = set_profile(sim, 0, &["led_effect=default"]);
    assert!(!r.unwrap().written);
    assert_eq!(sim.requests[12..], ["GetSection", "Save", "GetSection"], "the third command");
    assert!(log.iter().any(|l| l.contains("nothing to write")), "{log:?}");
}

#[test]
fn set_profile_on_an_empty_slot_sends_nothing() {
    let (sim, r, _) = set_profile(Sim::new(), 3, &["led_effect=rainbow"]);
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
    let e = edits(&["led_effect=rainbow"]);
    let r = profile::set_profile(&mut c, &info(), &mut Seq::new(1), 3, &e, SAVE, true, &mut |s| log.push(s));
    let out = r.unwrap();
    assert!(out.created && out.written);
    assert_eq!(c.dev.requests, ["GetSection", "Begin", "Put", "Apply", "Save", "GetSection"]);
    let rainbow = Some(EffectChoice::Effect(EffectSpeed::new(LedEffect::Rainbow)));
    let want = padii_proto::padii_config::Profile { led_effect: rainbow, ..factory_default(model) };
    assert_eq!(c.dev.puts, [(SectionRef::Profile(3), enc(&want.to_record()))]);
    assert_eq!(c.dev.profile(3).led_effect, Some(EffectSpeed::new(LedEffect::Rainbow)));
    assert!(log.iter().any(|l| l.contains("--new")), "{log:?}");
    // The factory profile alone (`led_effect=default`) is a write too.
    let e = edits(&["led_effect=default"]);
    let r = profile::set_profile(&mut c, &info(), &mut Seq::new(20), 4, &e, SAVE, true, &mut |_| {});
    assert!(r.unwrap().written);
}

#[test]
fn set_profile_bad_edits_send_nothing() {
    for bad in
        ["led_effect=nope", "rumble_leds=loud", "socd=offf", "dpad_mode=left", "led_colours=custom:16", "leds=rainbow"]
    {
        let (sim, r, _) = set_profile(Sim::new(), 0, &[bad]);
        assert!(r.is_err(), "{bad}");
        assert!(sim.requests.is_empty(), "{bad}: {:?}", sim.requests);
    }
}

/// The pad refuses a profile that names an empty preset slot (`216`):
/// the error says what to do, and nothing is saved.
#[test]
fn set_profile_leds_to_an_empty_preset_is_refused() {
    let (sim, r, _) = set_profile(Sim::new(), 0, &["led_colours=custom:5"]);
    let e = r.unwrap_err();
    assert!(e.contains("216") && e.contains("profile[0].led_colours") && e.contains("padctl preset put"), "{e}");
    assert_eq!(sim.requests, ["GetSection", "Begin", "Put", "Apply"]);
    assert_eq!(sim.profile(0).led_colours, None);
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
            "led_effect",
            "led_colours",
            "turbo",
            "rumble_effect",
            "rumble_colour",
            "rumble_blink_by",
            "rumble_speed",
            "key_colours",
            "variants",
            "favourites",
            "added_buttons",
            "added_sticks",
            "added_dead_zone",
            "added_gyro",
            "added_rumble"
        ]
    );
    assert!(lines.iter().all(|l| l.set.is_none()), "the factory profile: {lines:?}");
    let t = global::show(&lines);
    assert!(t.contains("global fallback") && t.contains("blink") && t.contains("turbo"), "{t}");
    // An empty slot reads as None.
    let (rec, _) = profile::read(&mut c, &info(), &mut Seq::new(9), 5).unwrap();
    assert_eq!(rec, None);
}

/// padii-config's golden preset (`led-preset-s16`): a preset from before
/// round 18 with its old effect (Static at 50). `preset put` writes
/// colours only, so the bytes sent are the golden ones once the old
/// effect is the record's.
#[test]
fn preset_put_keeps_an_old_effect_and_sends_the_golden_preset() {
    let e =
        ["name=Arcade", "pressed=#FFFFFF", "colours=b1:#0000FF,b2:#FF0000,b3:#00FF00,b4:#FFFF00,r1:#FF00FF,l1:#00FFFF"];
    let mut sim = Sim::new();
    let old = LedPresetRecord { effect: Some(LedEffect::Static), speed: Some(50), ..Default::default() };
    sim.ram.insert(SectionId::LedPreset(2), enc(&old));
    let (sim, r) = put_preset(sim, 2, &e);
    let out = r.unwrap();
    assert!(out.written);
    assert_eq!(sim.requests, ["GetSection", "Begin", "Put", "Apply", "Save", "GetSection"]);
    assert_eq!(sim.puts, [(SectionRef::LedPreset(2), config_fixture("led-preset-s16.cbor"))]);
    assert_eq!(out.after.name.as_str(), "Arcade");
    assert_eq!(out.after.old_effect, Some(EffectSpeed::STATIC));
    assert_eq!(sim.flash, sim.ram);
    let (board, model) = s16();
    assert!(preset::show(&out.after, board, model).contains("old effect static:50"));
}

/// On an empty slot: colours only, no effect or speed in the record.
#[test]
fn preset_put_on_an_empty_slot_writes_colours_only() {
    let (sim, r) = put_preset(Sim::new(), 2, &["name=Arcade", "colours=b1:#0000FF"]);
    let out = r.unwrap();
    assert_eq!(out.before, None);
    let rec: LedPresetRecord = decode_section(&sim.puts[0].1).unwrap();
    assert_eq!((rec.effect, rec.speed), (None, None));
    assert_eq!(out.after.old_effect, None);
}

#[test]
fn preset_put_changes_only_the_fields_given() {
    let (_, model) = s16();
    let (sim, r) = put_preset(Sim::new().with_preset(3), 3, &["pressed=#102030"]);
    let out = r.unwrap();
    let before = out.before.unwrap();
    assert_eq!(out.after.pressed, Some(Rgb(0x10_2030)));
    assert_eq!(out.after.colours, before.colours, "the colours kept");
    assert_eq!(out.after.name, before.name);
    assert_eq!(out.after.old_effect, before.old_effect, "the old effect kept");
    // Every key one colour.
    let (sim, r) = put_preset(sim, 3, &["colours=all:#202020"]);
    let out = r.unwrap();
    assert_eq!(out.after.colours.len(), model.keys.len());
    assert!(out.after.colours.iter().all(|(_, c)| *c == Rgb(0x20_2020)));
    // The old effect dropped.
    let (_, r) = put_preset(sim, 3, &["effect=default"]);
    assert_eq!(r.unwrap().after.old_effect, None);
}

#[test]
fn preset_put_bad_edits_send_nothing() {
    for bad in ["speed=101", "effect=rainbow", "colours=x9:#FF0000"] {
        let (sim, r) = put_preset(Sim::new(), 0, &[bad]);
        assert!(r.is_err(), "{bad}");
        assert!(sim.requests.is_empty(), "{bad}");
    }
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

/// `preset clear 3`: the request is padii-proto's golden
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

/// A slot still in use: padii-proto's golden refusal (`216` at
/// `profile[1].led_colours`). The error names the field and what to do; no save.
#[test]
fn preset_clear_of_a_slot_in_use_is_refused_clearly() {
    let mut sim = Sim::new().with_preset(3);
    sim.clear = Some("00-error-preset-in-use.rep.cbor");
    let mut c = Client::new(sim);
    let e = preset::clear(&mut c, &info(), &mut Seq::new(1), 3, SAVE, &mut |_| {}).unwrap_err();
    assert!(e.contains("216") && e.contains("profile[1].led_colours"), "{e}");
    assert!(e.contains("padctl set profile N led_colours="), "{e}");
    assert_eq!(c.dev.requests, ["ListLedPresets", "ClearLedPreset"], "no Save");
}

/// The same refusal from the scripted pad's own check, end to end: the
/// profile names the slot, then names an effect, then the clear works.
#[test]
fn preset_clear_after_the_profile_lets_go() {
    let (sim, r, _) = set_profile(Sim::new().with_preset(1), 0, &["led_colours=custom:1"]);
    r.unwrap();
    let mut c = Client::new(sim);
    let e = preset::clear(&mut c, &info(), &mut Seq::new(1), 1, SAVE, &mut |_| {}).unwrap_err();
    assert!(e.contains("216") && e.contains("profile[0].led_colours"), "{e}");
    let (sim, r, _) = set_profile(c.dev, 0, &["led_colours=jewels"]);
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
fn global_effect_colours_and_fallbacks() {
    let mut r = padii_proto::padii_config::GlobalRecord::default();
    global::set(&mut r, "led_effect=ripple:20").unwrap();
    global::set(&mut r, "led_colours=four-colours").unwrap();
    global::set(&mut r, "effect_fallback=static").unwrap();
    global::set(&mut r, "colours_fallback=custom:2").unwrap();
    assert_eq!(r.led_effect, Some(EffectSpeed { effect: LedEffect::Ripple, speed: 20 }));
    assert_eq!(r.led_colours, Some(LedColours::Set(ColourSet::FourColours)));
    assert_eq!((r.effect_fallback, r.colours_fallback), (Some(EffectSpeed::STATIC), Some(LedColours::Custom(2))));
    global::set(&mut r, "led_effect=from-profile").unwrap();
    global::set(&mut r, "led_colours=default").unwrap();
    assert_eq!((r.led_effect, r.led_colours), (None, None));
    for bad in ["effect_fallback=from-profile", "leds=rainbow", "led_fallback=custom:2", "led_colours=chase"] {
        assert!(global::set(&mut r, bad).is_err(), "{bad}");
    }
}

/// `key=` and `shift=` (M7 phase 2, the macro round): one entry each,
/// in key order; `shift=KEY:default` removes the entry; `key_lines`
/// names them.
#[test]
fn key_and_shift_edits() {
    use padii_proto::padii_config::{Button, KeyAction};
    let (_, model) = s16();
    let mut r = factory_default(model).to_record();
    profile::set(&mut r, "key=r3:macro-0").unwrap();
    profile::set(&mut r, "shift=l3:macro-15").unwrap();
    profile::set(&mut r, "shift=b2:south").unwrap();
    assert_eq!(r.map.as_ref().unwrap().get(keys::R3), Some(&KeyAction::Macro(0)));
    let shift = r.shift.as_ref().unwrap();
    assert_eq!(shift.get(keys::L3), Some(&KeyAction::Macro(15)));
    assert_eq!(shift.get(keys::B2), Some(&KeyAction::Button(Button::South)));
    profile::set(&mut r, "shift=b2:default").unwrap();
    assert_eq!(r.shift.as_ref().unwrap().get(keys::B2), None);
    let lines = profile::key_lines(&r);
    assert!(lines[0].contains("r3=macro-0"), "{lines:?}");
    assert_eq!(lines[1], "shift: l3=macro-15");
    for bad in ["key=r3", "key=zz:south", "key=r3:macro-16", "shift=r3:what"] {
        assert!(profile::set(&mut r, bad).is_err(), "{bad}");
    }
}

/// `profiles`: one line per slot, with the macros hash (field 7).
#[test]
fn the_profiles_list() {
    use padii_proto::padii_config::WireText;
    let e = ProfileEntry {
        slot: 3,
        name: WireText::Ok("Fighter".try_into().unwrap()),
        enabled: true,
        hash: 0x1234_5678,
        labels_hash: None,
        screen_hash: None,
        splash_hash: None,
        macros_hash: Some(0xCAFE_F00D),
    };
    let out = profile::show_list(&[e]);
    assert!(out.starts_with("slot  3  Fighter "), "{out}");
    assert!(out.contains("hash 0x12345678") && out.contains("labels -") && out.contains("macros 0xcafef00d"), "{out}");
    assert_eq!(profile::show_list(&[]), "no profiles\n");
}

// --- the profile's name (2026-11-11) ----------------------------------------------

/// A pad that gives the name's limit in `Hello` field 21: 24 characters,
/// 96 bytes.
fn info_named() -> PadInfo {
    PadInfo { name_len: 96, profile_name: Some(padii_proto::NameLimit { chars: 24, bytes: 96 }), ..info() }
}

fn set_named(sim: Sim, info: &PadInfo, n: u8, e: &[&str], create: bool) -> (Sim, Result<profile::SetOutcome, String>) {
    let mut c = Client::new(sim);
    let r = profile::set_profile(&mut c, info, &mut Seq::new(100), n, &edits(e), SAVE, create, &mut |_| {});
    (c.dev, r)
}

/// The meta record `{0: 1, 1: name, 2: enabled}` as CBOR, written by
/// hand from the CDDL (a name of fewer than 24 bytes).
fn meta_cbor(name: &str, enabled: bool) -> Vec<u8> {
    assert!(name.len() < 24, "a one-byte text head");
    let mut b = vec![0xA3, 0x00, 0x01, 0x01, 0x60 + name.len() as u8];
    b.extend_from_slice(name.as_bytes());
    b.extend_from_slice(&[0x02, if enabled { 0xF5 } else { 0xF4 }]);
    b
}

fn name_of(m: Option<&ProfileMetaRecord>) -> Option<String> {
    m.and_then(|m| m.name.as_ref()).and_then(|t| t.as_str()).map(String::from)
}

/// `name=Default` on a slot with no meta record: the bytes sent are
/// padii-config's golden `factory-meta.cbor`, and only the meta record goes.
#[test]
fn set_profile_name_sends_the_golden_meta_record() {
    let (sim, r) = set_named(Sim::new(), &info_named(), 0, &["name=Default"], false);
    let out = r.unwrap();
    assert_eq!(sim.requests, ["GetSection", "GetSection", "Begin", "Put", "Apply", "Save", "GetSection", "GetSection"]);
    assert_eq!(sim.puts, [(SectionRef::ProfileMeta(0), config_fixture("factory-meta.cbor"))]);
    assert!(!out.written, "the profile record did not change");
    let name = out.name.unwrap();
    assert!(name.written);
    assert_eq!(name_of(name.before.as_ref()), None);
    assert_eq!(name_of(name.after.as_ref()).as_deref(), Some("Default"));
    assert_eq!(profile::name_line(name.after.as_ref()).value, "\"Default\"");
}

/// A name and a profile field: one transaction (one `Apply`) with both
/// records. The cycle flag of the old meta record stays.
#[test]
fn set_profile_name_and_a_field_in_one_transaction() {
    let mut sim = Sim::new();
    sim.ram.insert(SectionId::ProfileMeta(0), meta_cbor("Old", false));
    let (sim, r) = set_named(sim, &info_named(), 0, &["socd=neutral", "name=Street Fighter 6"], false);
    let out = r.unwrap();
    assert_eq!(sim.requests.iter().filter(|r| *r == "Apply").count(), 1, "{:?}", sim.requests);
    assert_eq!(sim.puts.len(), 2);
    assert_eq!(sim.puts[0].0, SectionRef::Profile(0));
    assert_eq!(sim.puts[1], (SectionRef::ProfileMeta(0), meta_cbor("Street Fighter 6", false)));
    assert!(out.written && out.name.as_ref().unwrap().written);
    assert_eq!(sim.profile(0).socd, Some(SocdCode::Neutral));
    assert_eq!(sim.meta(0).unwrap().enabled, Some(false));
    assert_eq!(name_of(sim.meta(0).as_ref()).as_deref(), Some("Street Fighter 6"));
}

/// `name=` and `name=default` clear the name; a clear of no name writes
/// nothing.
#[test]
fn set_profile_name_clears() {
    for clear in ["name=", "name=default", " name = default "] {
        let mut sim = Sim::new();
        sim.ram.insert(SectionId::ProfileMeta(0), meta_cbor("Old", true));
        let (sim, r) = set_named(sim, &info_named(), 0, &[clear], false);
        let name = r.unwrap().name.unwrap();
        assert!(name.written, "{clear}");
        assert_eq!(sim.puts, [(SectionRef::ProfileMeta(0), meta_cbor("", true))], "{clear}");
        assert_eq!(name_of(name.after.as_ref()).as_deref(), Some(""));
        let line = profile::name_line(name.after.as_ref());
        assert_eq!((line.value.as_str(), line.set), ("no name", None));
        assert_eq!(profile::name_line(name.before.as_ref()).set.as_deref(), Some("no name"));
    }
    let (sim, r) = set_named(Sim::new(), &info_named(), 0, &["name="], false);
    assert!(!r.unwrap().name.unwrap().written);
    assert!(!sim.requests.iter().any(|r| r == "Begin"), "{:?}", sim.requests);
}

/// The limit in characters, counted as the pad counts them; a multibyte
/// name. Nothing is sent for a name over the limit.
#[test]
fn set_profile_name_too_long_sends_nothing() {
    // 24 characters of 4 bytes: 96 bytes, at the limit.
    let full = "😀".repeat(24);
    let (sim, r) = set_named(Sim::new(), &info_named(), 0, &[&format!("name={full}")], false);
    assert!(r.unwrap().name.unwrap().written);
    assert_eq!(name_of(sim.meta(0).as_ref()), Some(full));
    // 25 characters of 2 bytes: 50 bytes, but one character too many.
    let (sim, r) = set_named(Sim::new(), &info_named(), 0, &[&format!("name={}", "é".repeat(25))], false);
    let e = r.unwrap_err();
    assert!(e.contains("25 characters") && e.contains("at most 24 characters"), "{e}");
    assert!(sim.requests.is_empty(), "{:?}", sim.requests);
    // padctl's own check, before it opens the pad.
    let e = profile::check_edits(&edits(&[&format!("name={}", "a".repeat(25))])).unwrap_err();
    assert!(e.contains("at most 24 characters"), "{e}");
    // An older pad: no field 21, `name_len` 16 bytes. 14 characters in 20
    // bytes are too long there.
    let (sim, r) = set_named(Sim::new(), &info(), 0, &["name=Ação Ação Ação"], false);
    let e = r.unwrap_err();
    assert!(e.contains("20 bytes") && e.contains("at most 16 characters (16 bytes"), "{e}");
    assert!(sim.requests.is_empty(), "{:?}", sim.requests);
    let (_, r) = set_named(Sim::new(), &info(), 0, &["name=Ação Ação"], false);
    assert!(r.is_ok(), "{r:?}");
}

/// `--new` with a name only: the factory profile and the meta record go
/// in one transaction.
#[test]
fn set_profile_new_with_a_name() {
    let (_, model) = s16();
    let (sim, r) = set_named(Sim::new(), &info_named(), 3, &["name=Street Fighter 6"], true);
    let out = r.unwrap();
    assert!(out.created && out.written);
    assert_eq!(
        sim.requests,
        ["GetSection", "GetSection", "Begin", "Put", "Put", "Apply", "Save", "GetSection", "GetSection"]
    );
    assert_eq!(
        sim.puts,
        [
            (SectionRef::Profile(3), enc(&factory_default(model).to_record())),
            (SectionRef::ProfileMeta(3), meta_cbor("Street Fighter 6", true)),
        ]
    );
    assert_eq!(name_of(out.name.unwrap().after.as_ref()).as_deref(), Some("Street Fighter 6"));
    // Without --new an empty slot is refused before the meta read.
    let (sim, r) = set_named(Sim::new(), &info_named(), 4, &["name=X"], false);
    assert!(r.unwrap_err().contains("--new"));
    assert_eq!(sim.requests, ["GetSection"]);
}

/// `get profile`'s name line, from the meta record read back.
#[test]
fn get_profile_shows_the_name() {
    let mut sim = Sim::new();
    sim.ram.insert(SectionId::ProfileMeta(0), meta_cbor("Fighter", true));
    let mut c = Client::new(sim);
    let (meta, _) = profile::read_meta(&mut c, &info(), &mut Seq::new(1), 0).unwrap();
    let line = profile::name_line(meta.as_ref());
    assert_eq!((line.field, line.value.as_str(), line.set.as_deref()), ("name", "\"Fighter\"", Some("no name")));
    let (meta, _) = profile::read_meta(&mut c, &info(), &mut Seq::new(5), 5).unwrap();
    assert_eq!(meta, None);
    assert_eq!(profile::name_line(None).value, "no name");
}
