//! The control channel's state machine (M2 part C, design §8.10): the
//! firmware's USB side (`front.rs`) and core 1's work (`channel/`),
//! with a fake USB (setup packets and data on EP0, frames on the vendor
//! interface) and padii-store's mock flash in place of core 0.
//!
//! Every message, the retries, the eviction, `Busy`, a transaction whose
//! CRC fails (nothing changes), a stale `Begin` (`301`), a newer config
//! (`302`), and a host's `SetProfile` over unsaved changes (`307`).
mod pad;

use pad::*;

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
    assert_eq!((h.magic, h.major, h.board, h.model_id), (padii_proto::HELLO_MAGIC, 2, BOARD.id, MODEL.id));
    assert_eq!((h.build_id, h.board_uid, h.key_count), ("test+", [1, 2, 3, 4, 5, 6, 7, 8], MODEL.keys.len() as u8));
    assert_eq!(h.model_hash, padii_proto::model_hash(&BOARD, &MODEL));
    assert!(h.capabilities.has(Cap::VendorInterface) && h.capabilities.has(Cap::FactoryReset));
    assert!(!h.capabilities.has(Cap::RestartConfigIdentity));
    assert_eq!(h.staging_len, channel::STAGING_LEN as u16);
    assert!(h.capabilities.has(Cap::Choices));
    assert_eq!(
        (h.unsaved_sections, h.staged_sections),
        (Some(channel::OVERLAY as u8), Some(channel::STAGED_SECTIONS as u8))
    );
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
        Ep0Op::ListChoices(ListChoices { kind: 0, first: 0 }),
        Ep0Op::ListChoices(ListChoices { kind: 0, first: 8 }),
        Ep0Op::ListChoices(ListChoices { kind: 1, first: 3 }),
        Ep0Op::ListChoices(ListChoices { kind: 9, first: 0 }),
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
    let all = Some(u32::MAX);
    let p = ProfileEntry {
        slot: 15,
        name: name.clone().unwrap(),
        enabled: true,
        hash: u32::MAX,
        labels_hash: None,
        screen_hash: None,
        splash_hash: None,
        macros_hash: None,
    };
    let len = |p: &ProfileEntry| {
        let mut c = [0u8; 64];
        let mut cur = minicbor::encode::write::Cursor::new(&mut c[..]);
        minicbor::encode(p, &mut cur).unwrap();
        cur.position()
    };
    let longest = len(&p);
    let with_images =
        len(&ProfileEntry { labels_hash: all, screen_hash: all, splash_hash: all, macros_hash: all, ..p.clone() });
    assert!(with_images <= pad_rp_host_tests::front::ENTRY_BYTES);
    // A full list with no images and a full batch fit a frame; with the
    // images and the macros, 9 entries and `next` (2026-11-06, 2026-11-10).
    assert!(8 + 6 + 16 * longest <= MAX_FRAME_LEN);
    assert!(8 + 8 + 9 * with_images <= MAX_FRAME_LEN);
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
    minicbor::encode(padii_proto::ModelView::new(&BOARD, &MODEL), &mut c).unwrap();
    let n = c.position();
    assert_eq!(bytes, want[..n]);
    assert_eq!(padii_proto::crc32(&bytes), padii_proto::model_hash(&BOARD, &MODEL));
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

/// Core 1 takes a request from the EP0 inbox, then computes its CRC-32
/// out of the lock, then admits it: two lock sessions. A Collect between
/// them is Pending, not `103` with token 0 (which a host reads as `306`:
/// the vpad backup test failed in half of its runs).
#[test]
fn a_collect_between_the_take_and_the_admit_is_pending() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut b = [0u8; MAX_FRAME_LEN];
    let n = Request::ClearGameSlot(ClearGameSlot {}).to_frame(Header::request(t, 9), &mut b).unwrap();
    assert!(pad.submit(&b[..n]));
    assert!(pad.front.with(Front::take_work).is_some());
    let h = header(&pad.collect(9));
    assert!(h.is_pending() && h.token == t && h.seq == 9, "{h:?}");
    // The same frame again (a retry) while core 1 has it: taken.
    assert!(pad.submit(&b[..n]));
    // Core 1 admits and finishes it (as serve does); then the reply.
    let (h, crc) = pad_rp_host_tests::front::frame_key(&b[..n]).unwrap();
    pad.front.with(|f| f.admit(h, crc));
    let h = header(&pad.collect(9));
    assert!(h.is_pending() && h.token == t, "{h:?}");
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
    assert_eq!((pad.cfg.slot, pad.cfg.profile.settings.socd), (3, padii_core::SocdMode::UpPriority));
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
    map.set(padii_boards::KeyId(99), KeyAction::None).unwrap();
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
        (Put { section: SectionRef::ProfileMeta(1), offset: 0, bytes: &[0; 113] }, Code::BadLength),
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
    let apply = Request::Apply(Apply { len: p.len() as u32, crc: padii_proto::crc32(&p) });
    assert_eq!(code(&pad.error(t, 6, &apply)), Code::ConfigChanged);
    assert_eq!(pad.profiles().len(), 1);
}

/// A rumble code that this build does not know is refused on a write
/// (2026-10-29): `207`, the path names the part. A known one is fine.
#[test]
fn an_unknown_rumble_code_is_refused() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let with = |effect, colour| ProfileRecord {
        rumble: Some(RumbleRecord { effect: Some(effect), colour, ..Default::default() }),
        ..profile_rec(SocdCode::Neutral)
    };
    let p = record(&with(200, None));
    let e = error_of(&pad.transaction(t, &mut seq, &[(SectionRef::Profile(1), &p)], false));
    assert_eq!((code(&e), e.path.clone()), (Code::UnknownCode, WireText::new("profile[1].rumble.effect")));
    let p = record(&with(RumbleEffect::Fire.code(), Some(99)));
    let e = error_of(&pad.transaction(t, &mut seq, &[(SectionRef::Profile(1), &p)], false));
    assert_eq!((code(&e), e.path.clone()), (Code::UnknownCode, WireText::new("profile[1].rumble.colour")));
    let p = record(&with(RumbleEffect::Fire.code(), Some(SolidColour::Red.code())));
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Profile(1), &p)], false);
    assert!(matches!(reply(&f), Reply::Done { .. }), "{:?}", reply(&f));
}

#[test]
fn presets_named_must_exist() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    let p = record(&ProfileRecord { led_colours: Some(LedColours::Custom(2)), ..profile_rec(SocdCode::Neutral) });
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Profile(1), &p)], false);
    let e = error_of(&f);
    assert_eq!((code(&e), e.path.clone()), (Code::NoPreset, WireText::new("profile[1].led_colours")));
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
    assert_eq!(e.hash, padii_proto::crc32(&bytes));
    // In use: not cleared.
    seq += 1;
    let e = pad.error(t, seq, &Request::ClearLedPreset(ClearLedPreset { slot: 2 }));
    assert_eq!((code(&e), e.path.clone()), (Code::NoPreset, WireText::new("profile[1].led_colours")));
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
    // A profile with fields 25..35 that this firmware does not know.
    let mut buf = [0u8; 64];
    let mut c = minicbor::encode::write::Cursor::new(&mut buf[..]);
    let mut e = minicbor::Encoder::new(&mut c);
    e.map(11).unwrap().u8(0).unwrap().u8(1).unwrap();
    for k in 25..35u8 {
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
    assert_eq!(pad.svc.runtime(&pad.cfg, &ENV).settings.socd, padii_core::SocdMode::FirstWins);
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
        let mut store = Flash(store, 0, Box::default());
        let r0 = store.0.flash().reads;
        block_on(config::boot(&mut store.0, &MODEL, None));
        let mut svc = Service::new(0xC0FFEE);
        block_on(svc.boot(&mut store, &ENV));
        let reads = store.0.flash().reads - r0;
        // 3 loads, then 64 (each slot's meta, content and macros, each
        // preset); of them only the globals and slot 3's content and name
        // are stored: one record each, a header and the data. The other
        // keys are not in the store's key set: no flash read.
        assert_eq!(store.1, 64);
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
    async fn load(&mut self, key: padii_store::Key, out: &mut [u8]) -> Result<Option<usize>, padii_store::Error> {
        let mut buf = [0u8; 512];
        let op = Ep0Op::Collect { seq: self.seq };
        let n = self.front.with(|f| f.control_in(&op.setup(512), &NOW, || 1, &mut buf)).unwrap();
        self.seen.push(header(&buf[..n]));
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
    let served = block_on(channel::serve(
        front,
        svc,
        cfg,
        &ENV,
        &mut watching,
        &NOW,
        || 2,
        &mut out,
        channel::Publish { layer: false, hello: None },
    ))
    .unwrap();
    assert_eq!(served.handled.pc, Some(Pc::Reverted));
    assert_eq!(watching.seen.len(), 3 + 2, "the globals, the active slot, slot 5");
    assert!(watching.seen.iter().all(|h| h.is_pending() && h.token == t && h.seq == seq), "{:?}", watching.seen);
    assert!(
        block_on(channel::serve(
            front,
            svc,
            cfg,
            &ENV,
            &mut watching,
            &NOW,
            || 2,
            &mut out,
            channel::Publish { layer: false, hello: None }
        ))
        .is_none()
    );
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
    assert_eq!((pad.cfg.slot, pad.cfg.profile.settings.socd), (3, padii_core::SocdMode::UpPriority));
    assert_eq!(pad.cfg.unsaved_parts().collect::<Vec<_>>(), [config::Part::Profile]);
    assert_ne!(pad.status().flags & status_flags::UNSAVED, 0);
    // A later edit, then a save: the edit is what the flash gets.
    pad.cfg.edit_profile(|p| p.settings.socd = padii_core::SocdMode::FirstWins);
    seq += 1;
    pad.done(t, seq, &Request::Save(Save { force: None }));
    assert_eq!(pad.status().flags & status_flags::UNSAVED, 0);
    drop(pad);
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    seq += 1;
    pad.done(t, seq, &Request::SetProfile(SetProfile { slot: 3, persist: false, confirm: None }));
    assert_eq!(pad.cfg.profile.settings.socd, padii_core::SocdMode::FirstWins);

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
    let mut down = channel::DownActions::NONE;
    let e = RawEdge { time_us: 5, before: 0, after: 1 << b1 | 1 << left, game: 1 << b1, shifted: 1 << left };
    let edges: Vec<_> = a.edges(&e, &mut down, 5).collect();
    let b1_edge = edges.iter().find(|x| x.key == keys::B1.0).unwrap();
    assert_eq!((b1_edge.down, b1_edge.action), (true, cfg.profile.map.get(keys::B1).copied()));
    let left_edge = edges.iter().find(|x| x.key == keys::LEFT.0).unwrap();
    assert_eq!(left_edge.action, None, "a system action is not a key's action");
    // Up: the down edge's action.
    let e = RawEdge { time_us: 6, before: 1 << b1, after: 0, game: 1 << b1, shifted: 0 };
    let edges: Vec<_> = a.edges(&e, &mut down, 6).collect();
    assert_eq!((edges[0].down, edges[0].action), (false, cfg.profile.map.get(keys::B1).copied()));
    // B1 shifted: Start, down and up.
    let e = RawEdge { time_us: 7, before: 0, after: 1 << b1, game: 0, shifted: 1 << b1 };
    assert_eq!(a.edges(&e, &mut down, 7).next().unwrap().action, Some(KeyAction::Button(Button::Start)));
    let e = RawEdge { time_us: 8, before: 1 << b1, after: 0, game: 0, shifted: 1 << b1 };
    let edges: Vec<_> = a.edges(&e, &mut down, 8).collect();
    assert_eq!((edges[0].down, edges[0].action), (false, Some(KeyAction::Button(Button::Start))));
    // Neither: the Fn key, the layer.
    let e = RawEdge { time_us: 9, before: 0, after: 1 << b1, game: 0, shifted: 0 };
    assert_eq!(a.edges(&e, &mut down, 9).next().unwrap().action, None);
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
    use padii_screen::FrameBuffer;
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
    for theme in padii_screen::themes::THEMES {
        for pc in all {
            let (title, value) = Message::Pc(pc).text();
            let mut fb = FrameBuffer::new();
            assert!(padii_screen::draw_banner(&mut fb, theme, title, &value).unwrap(), "{} {pc:?}", theme.id);
        }
    }
}

/// `time_us` never goes back in seq order (design §8.10): a key edge
/// that waited in core 1's queue while the config service pushed an event
/// gets that event's time. The clock wraps: a time just after the wrap
/// is after one just before it.
#[test]
fn event_times_never_go_back_in_seq_order() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    pad.hello();
    let since = pad.front.with(|f| f.event_seq());
    let base = u32::MAX - 2_000;
    for (t, kind) in [
        (base, EventKind::ConfigChanged(1)),
        // An edge from before the event above: held at `base`.
        (base - 100, EventKind::ConfigChanged(2)),
        (base + 500, EventKind::ConfigChanged(3)),
        // After the wrap: later, not earlier.
        (20, EventKind::ConfigChanged(4)),
        // Before the wrap again: held at 20.
        (u32::MAX - 10, EventKind::ConfigChanged(5)),
    ] {
        channel::push_event(&pad.front, t, kind);
    }
    let Reply::Events(b) = reply(&pad.ep0_in(Ep0Op::Events(Events { since })).unwrap()) else { panic!() };
    let times: Vec<u32> = b.events.iter().map(|e| e.time_us).collect();
    assert_eq!(times, [base, base, base + 500, 20, 20]);
}

/// After a long quiet period, a new event keeps its own time (gamepadii
/// W2, 2026-11-06). The S16 was quiet from 430 s to 3526 s of uptime:
/// more than half the 32-bit wrap, so the new time looked "before"
/// 430 s, and every later key edge got 430 s. Two edges some ms apart
/// must have different times. A time at most 1 s back is still held.
#[test]
fn event_times_after_a_long_quiet_period_are_new() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    pad.hello();
    let since = pad.front.with(|f| f.event_seq());
    for (t, kind) in [
        (430_376_634, EventKind::ConfigChanged(1)),
        // 3096 s later: more than 2^31 µs.
        (3_526_000_000, EventKind::ConfigChanged(2)),
        (3_526_012_000, EventKind::ConfigChanged(3)),
        (3_526_030_000, EventKind::ConfigChanged(4)),
        // 1 s back, at the limit: held.
        (3_525_030_000, EventKind::ConfigChanged(5)),
        // More than 1 s back: its own time.
        (3_525_029_999, EventKind::ConfigChanged(6)),
    ] {
        channel::push_event(&pad.front, t, kind);
    }
    let Reply::Events(b) = reply(&pad.ep0_in(Ep0Op::Events(Events { since })).unwrap()) else { panic!() };
    let times: Vec<u32> = b.events.iter().map(|e| e.time_us).collect();
    assert_eq!(times, [430_376_634, 3_526_000_000, 3_526_012_000, 3_526_030_000, 3_526_030_000, 3_525_029_999]);
}
