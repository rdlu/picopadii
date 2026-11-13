//! The config backup and restore (M4 part D) with padii-client against
//! the firmware's own channel code, in the process: vpad's `Channel`
//! (the config service on a RAM store) behind an `Ep0`, with no kernel
//! modules. A backup, a factory reset, a restore, the same config hash;
//! then another model, unsaved changes, a restore in batches, and a
//! restore cut off halfway (the flash keeps the old config).

use pad_rp_host_tests::mode::Mode;
use padii_client::{Backup, Client, Ep0, FlashState, RestoreError, RestoreOptions, TransportError};
use padii_proto::Request;
use padii_proto::envelope::id;
use padii_proto::ep0::Setup;
use padii_proto::msg::{SectionRef, SetProfile, status_flags};
use padii_proto::padii_config::{
    GlobalRecord, LedColours, LedPresetRecord, ProfileMetaRecord, Rgb, WireText, decode_section, encode_section,
};
use padii_proto::session::Seq;
use vpad::channel::Channel;
use vpad::gadget::Shared;

/// The EP0 of the virtual pad. `cut_at`: the transport dies at the
/// Submit of this message ID, and every transfer after it fails.
struct Dev {
    ch: Channel,
    cut_at: Option<u8>,
    dead: bool,
}

impl Dev {
    fn new(ch: &Channel) -> Self {
        Self { ch: ch.clone(), cut_at: None, dead: false }
    }
}

impl Ep0 for Dev {
    fn control_in(&mut self, setup: Setup) -> Result<Vec<u8>, TransportError> {
        if self.dead {
            return Err(TransportError::Disconnected);
        }
        self.ch.control_in(&setup).ok_or(TransportError::Stall)
    }

    fn control_out(&mut self, setup: Setup, data: &[u8]) -> Result<(), TransportError> {
        // A frame: the 8-byte header, then `[id, body]` (0x82, id < 24).
        if self.dead || (self.cut_at.is_some() && data.get(9).copied() == self.cut_at) {
            self.dead = true;
            return Err(TransportError::Disconnected);
        }
        match self.ch.control_out(&setup, data) {
            Some(true) => Ok(()),
            Some(false) | None => Err(TransportError::Stall),
        }
    }

    fn pause(&mut self) {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

struct Session {
    c: Client<Dev>,
    info: padii_client::PadInfo,
    seq: Seq,
}

fn session(ch: &Channel) -> Session {
    let mut c = Client::new(Dev::new(ch));
    let info = c.hello(0x4242).expect("Hello");
    Session { c, info, seq: Seq::new(1000) }
}

fn boot() -> Channel {
    Channel::start(Mode::Hid, true, *b"vpadbkup", Shared::default())
}

fn enc<R: padii_proto::padii_config::Record>(r: &R) -> Vec<u8> {
    let mut b = [0u8; 1024];
    let n = encode_section(r, &mut b).unwrap();
    b[..n].to_vec()
}

impl Session {
    fn read(&mut self, s: SectionRef) -> Vec<u8> {
        self.c.get_section(&self.info, &mut self.seq, s).unwrap().bytes
    }

    fn hash(&mut self) -> u32 {
        padii_client::config_hash(&self.c.read_config(&self.info, &mut self.seq).unwrap())
    }

    fn unsaved(&mut self) -> bool {
        self.c.status().unwrap().flags & status_flags::UNSAVED != 0
    }

    /// Writes `sections` in one transaction and saves.
    fn write_save(&mut self, sections: &[(SectionRef, Vec<u8>)]) {
        let gen_now = self.c.status().unwrap().config_gen;
        let s: Vec<(SectionRef, &[u8])> = sections.iter().map(|(r, b)| (*r, b.as_slice())).collect();
        self.c.write(&self.info, &mut self.seq, gen_now, &s).unwrap();
        self.c.save(&self.info, &mut self.seq, None).unwrap();
    }

    /// Profile slot `n`: slot 0's content, and the name `name`.
    fn profile(&mut self, n: u8, name: &str) -> [(SectionRef, Vec<u8>); 2] {
        let content = self.read(SectionRef::Profile(0));
        let meta = ProfileMetaRecord { name: WireText::new(name), enabled: Some(true), ..Default::default() };
        [(SectionRef::ProfileMeta(n), enc(&meta)), (SectionRef::Profile(n), content)]
    }

    /// The owner's kind of config: the globals changed (with a custom
    /// LED preset as the colours), one preset, profiles in slots 2 and 5;
    /// slot 2 active.
    fn configure(&mut self) {
        let mut g: GlobalRecord = decode_section(&self.read(SectionRef::Global)).unwrap();
        g.fn_hold_ms = Some(4000);
        g.led_colours = Some(LedColours::Custom(3));
        let preset =
            LedPresetRecord { name: WireText::new("blue"), pressed: Some(Rgb(0x00_20_40)), ..Default::default() };
        let mut w = vec![(SectionRef::LedPreset(3), enc(&preset)), (SectionRef::Global, enc(&g))];
        w.extend(self.profile(2, "Tekken"));
        w.extend(self.profile(5, "Celeste"));
        self.write_save(&w);
        let req = Request::SetProfile(SetProfile { slot: 2, persist: false, confirm: None });
        self.c.call(self.info.token, &mut self.seq, &req).unwrap();
        assert!(!self.unsaved());
    }

    /// `FactoryReset` (padii-client asks for the confirm token first);
    /// the virtual pad boots again from the empty store, and the host
    /// says `Hello` again.
    fn factory_reset(mut self, ch: &Channel) -> Session {
        let r = self.c.factory_reset(&self.info, &mut self.seq).unwrap();
        assert!(matches!(r, padii_client::Restarted::Done(Some(padii_proto::Effect::Reenumerates))), "{r:?}");
        session(ch)
    }
}

fn no_progress() -> impl FnMut(padii_client::Progress) {
    |_| {}
}

#[test]
fn backup_factory_reset_restore_gives_the_same_hash() {
    let ch = boot();
    let mut s = session(&ch);
    let factory = s.hash();
    s.configure();
    let b = s.c.backup(&s.info, &mut s.seq).unwrap();
    assert_eq!(b.model_id, s.info.model_id);
    assert_ne!(b.config_hash, factory);
    let refs: Vec<SectionRef> = b.sections.iter().map(|x| x.section).collect();
    use SectionRef::*;
    assert_eq!(
        refs,
        [Global, ProfileMeta(0), ProfileMeta(2), ProfileMeta(5), Profile(0), Profile(2), Profile(5), LedPreset(3)]
    );
    // The file, both ways.
    let file = b.to_bytes();
    let b = Backup::from_bytes(&file).unwrap();

    let mut s = s.factory_reset(&ch);
    assert_eq!(s.hash(), factory, "the factory reset");

    let mut steps = Vec::new();
    let r = s.c.restore(&s.info, &mut s.seq, &b, RestoreOptions::default(), &mut |p| steps.push(p)).unwrap();
    assert_eq!(r.batches, 1, "all or nothing");
    assert_eq!(r.config_hash, b.config_hash);
    assert_eq!(r.switched_from, None);
    assert!(r.cleared_profiles.is_empty() && r.cleared_presets.is_empty());
    assert_eq!(steps.len(), 2, "{steps:?}");
    assert!(!s.unsaved(), "saved");
    assert_eq!(s.hash(), b.config_hash);
    // From the flash: RAM again from it.
    s.c.revert(&s.info, &mut s.seq).unwrap();
    assert_eq!(s.hash(), b.config_hash, "the flash holds the restored config");
}

#[test]
fn a_restore_clears_the_slots_and_presets_that_the_backup_lacks() {
    let ch = boot();
    let mut s = session(&ch);
    let b = s.c.backup(&s.info, &mut s.seq).unwrap(); // the factory config
    s.configure(); // slot 2 active, slots 2 and 5, preset 3
    let r = s.c.restore(&s.info, &mut s.seq, &b, RestoreOptions::default(), &mut no_progress()).unwrap();
    assert_eq!(r.switched_from, Some(2), "the active slot is not in the backup");
    assert_eq!(r.cleared_profiles, [2, 5]);
    assert_eq!(r.cleared_presets, [3]);
    assert_eq!(s.c.status().unwrap().profile, 0);
    s.c.revert(&s.info, &mut s.seq).unwrap();
    assert_eq!(s.hash(), b.config_hash);
}

#[test]
fn another_model_is_refused_unless_allowed() {
    let ch = boot();
    let mut s = session(&ch);
    s.configure();
    let mut b = s.c.backup(&s.info, &mut s.seq).unwrap();
    let mut s = s.factory_reset(&ch);
    let before = s.hash();
    b.model_id = "haute42-s13".into();
    let e = s.c.restore(&s.info, &mut s.seq, &b, RestoreOptions::default(), &mut no_progress()).unwrap_err();
    assert!(matches!(e, RestoreError::OtherModel { .. }), "{e}");
    assert_eq!(e.flash(), FlashState::Old);
    assert_eq!(s.hash(), before, "nothing was written");
    // Allowed: the sections are valid for this model, so the pad takes them.
    let opts = RestoreOptions { other_model: true, ..Default::default() };
    let r = s.c.restore(&s.info, &mut s.seq, &b, opts, &mut no_progress()).unwrap();
    assert!(r.other_model);
    assert_eq!(s.hash(), b.config_hash);
}

#[test]
fn unsaved_changes_are_never_overwritten() {
    let ch = boot();
    let mut s = session(&ch);
    let b = s.c.backup(&s.info, &mut s.seq).unwrap();
    let gen_now = s.c.status().unwrap().config_gen;
    let w = s.profile(4, "unsaved");
    let w: Vec<(SectionRef, &[u8])> = w.iter().map(|(r, b)| (*r, b.as_slice())).collect();
    s.c.write(&s.info, &mut s.seq, gen_now, &w).unwrap();
    let e = s.c.restore(&s.info, &mut s.seq, &b, RestoreOptions::default(), &mut no_progress()).unwrap_err();
    assert!(matches!(e, RestoreError::Unsaved), "{e}");
    assert!(s.unsaved(), "the change is still there");
}

#[test]
fn a_large_config_restores_in_batches_only_when_allowed() {
    let ch = boot();
    let mut s = session(&ch);
    // Slots 1..=10: 20 unsaved sections, more than the pad holds before
    // a save (16). Written in two saves.
    for group in [1..=5u8, 6..=10] {
        let w: Vec<_> = group.flat_map(|n| s.profile(n, &format!("P{n}"))).collect();
        s.write_save(&w);
    }
    let b = s.c.backup(&s.info, &mut s.seq).unwrap();
    let mut s = s.factory_reset(&ch);
    let factory = s.hash();
    let e = s.c.restore(&s.info, &mut s.seq, &b, RestoreOptions::default(), &mut no_progress()).unwrap_err();
    assert!(matches!(e, RestoreError::NeedsBatches(2)), "{e}");
    assert_eq!(s.hash(), factory, "nothing was written");
    let opts = RestoreOptions { batches: true, ..Default::default() };
    let r = s.c.restore(&s.info, &mut s.seq, &b, opts, &mut no_progress()).unwrap();
    assert_eq!(r.batches, 2);
    s.c.revert(&s.info, &mut s.seq).unwrap();
    assert_eq!(s.hash(), b.config_hash);
}

/// The transport dies at a `Put`, at the `Apply` and at the `Save`: each
/// time the flash keeps the old config, and a `Revert` (or a restart)
/// brings it back.
#[test]
fn a_restore_cut_off_halfway_leaves_the_old_config_in_the_flash() {
    let ch = boot();
    let mut s = session(&ch);
    s.configure();
    let b = s.c.backup(&s.info, &mut s.seq).unwrap();
    let s = s.factory_reset(&ch);
    drop(s);
    for at in [id::PUT, id::APPLY, id::SAVE] {
        let mut s = session(&ch);
        let old = s.hash();
        s.c.dev.cut_at = Some(at);
        let e = s.c.restore(&s.info, &mut s.seq, &b, RestoreOptions::default(), &mut no_progress()).unwrap_err();
        match (&e, at) {
            (RestoreError::Failed { flash: FlashState::Old, reverted: false, .. }, id::PUT | id::APPLY) => {}
            // The Save did not reach the pad, but the restore cannot know.
            (RestoreError::Failed { flash: FlashState::Unknown, .. }, id::SAVE) => {}
            _ => panic!("cut at {at}: {e}"),
        }
        // A new host session: RAM can hold the write (cut at the Save),
        // the flash does not.
        let mut s = session(&ch);
        assert_eq!(s.unsaved(), at == id::SAVE, "cut at {at}");
        s.c.revert(&s.info, &mut s.seq).unwrap();
        assert_eq!(s.hash(), old, "cut at {at}: the flash keeps the old config");
    }
}

fn fixture(name: &str) -> Vec<u8> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/padii-proto/tests/fixtures").join(name);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// The game screen's sections (format 2, 2026-11-06): a backup holds
/// each slot's images; a restore writes them after its last `Save`,
/// clears the images that the backup lacks, and skips a slot whose
/// images are already the file's.
#[test]
fn a_restore_brings_back_the_images() {
    use SectionRef::*;
    let ch = boot();
    let mut s = session(&ch);
    s.configure();
    let (labels, screen, splash) = (fixture("labels-silksong.cbor"), fixture("screen-images.cbor"), vec![0x5A; 1024]);
    let parts: [(SectionRef, &[u8]); 3] = [(Labels(2), &labels), (Screen(2), &screen), (Splash(5), &splash)];
    s.c.put_images(&s.info, &mut s.seq, &parts).unwrap();
    assert!(!s.unsaved(), "images are never unsaved");
    let b = s.c.backup(&s.info, &mut s.seq).unwrap();
    assert_eq!(b.format(), padii_client::backup::FORMAT);
    let images: Vec<SectionRef> = b.sections.iter().map(|x| x.section).filter(|x| x.image().is_some()).collect();
    assert_eq!(images, [Labels(2), Screen(2), Splash(5)]);
    let b = Backup::from_bytes(&b.to_bytes()).unwrap();

    let mut s = s.factory_reset(&ch);
    assert!(s.c.get_image(&s.info, &mut s.seq, Labels(2)).unwrap().is_empty(), "the factory reset erases them");
    let mut steps = Vec::new();
    let r = s.c.restore(&s.info, &mut s.seq, &b, RestoreOptions::default(), &mut |p| steps.push(p)).unwrap();
    assert_eq!(r.image_slots, [2, 5]);
    assert!(steps.contains(&padii_client::Progress::Images { slot: 5 }), "{steps:?}");
    for (sec, bytes) in parts {
        assert_eq!(s.c.get_image(&s.info, &mut s.seq, sec).unwrap(), bytes, "{sec:?}");
    }
    assert_eq!(s.hash(), b.config_hash);

    // Images that the backup lacks go; slot 2 is already the file's.
    s.c.put_images(&s.info, &mut s.seq, &[(Splash(0), &splash)]).unwrap();
    let r = s.c.restore(&s.info, &mut s.seq, &b, RestoreOptions::default(), &mut no_progress()).unwrap();
    assert_eq!(r.image_slots, [0]);
    assert!(s.c.get_image(&s.info, &mut s.seq, Splash(0)).unwrap().is_empty());
}

impl Session {
    fn macros(&mut self, n: u8) -> Vec<u8> {
        self.c.get_macros(&self.info, &mut self.seq, SectionRef::Macros(n)).unwrap()
    }

    /// Writes slot `n`'s macros (empty: none) and saves.
    fn put_macros_save(&mut self, n: u8, bytes: &[u8]) {
        self.c.put_macros(&self.info, &mut self.seq, &[(SectionRef::Macros(n), bytes)]).unwrap();
        self.c.save(&self.info, &mut self.seq, None).unwrap();
    }
}

/// The macros (format 3, 2026-11-10): a backup holds each slot's macros;
/// a restore writes them in its batches, removes the macros of a slot
/// that the file holds with none, and skips a slot whose macros are
/// already the file's. Backup, restore, backup: the same file.
#[test]
fn a_restore_brings_back_the_macros() {
    use SectionRef::*;
    let ch = boot();
    let mut s = session(&ch);
    s.configure(); // slots 0, 2, 5; slot 2 active
    let fireball = fixture("macros-fireball.cbor");
    s.put_macros_save(2, &fireball);
    s.put_macros_save(5, &fireball);
    let b = s.c.backup(&s.info, &mut s.seq).unwrap();
    assert!(b.holds_macros);
    assert_eq!(b.format(), padii_client::backup::FORMAT);
    let macros: Vec<SectionRef> = b.sections.iter().map(|x| x.section).filter(|x| matches!(x, Macros(_))).collect();
    assert_eq!(macros, [Macros(2), Macros(5)]);
    let file = b.to_bytes();
    let b = Backup::from_bytes(&file).unwrap();

    // Other macros: slot 0 gets some, slot 5 loses its own.
    s.put_macros_save(0, &fireball);
    s.put_macros_save(5, &[]);
    let r = s.c.restore(&s.info, &mut s.seq, &b, RestoreOptions::default(), &mut no_progress()).unwrap();
    assert_eq!(r.batches, 1, "all or nothing");
    assert_eq!(r.macros_slots, [0, 5], "slot 2 is already the file's");
    assert!(!r.macros_left);
    assert!(!s.unsaved(), "saved");
    assert!(s.macros(0).is_empty(), "the file holds slot 0 with no macros");
    assert_eq!(s.macros(2), fireball);
    assert_eq!(s.macros(5), fireball);
    s.c.revert(&s.info, &mut s.seq).unwrap();
    assert_eq!(s.hash(), b.config_hash, "the flash holds the restored config");
    let again = s.c.backup(&s.info, &mut s.seq).unwrap();
    assert_eq!(again.to_bytes(), file, "backup, restore, backup: the same file");

    // After a factory reset: the macros come back with their slots.
    let mut s = s.factory_reset(&ch);
    assert!(s.macros(2).is_empty());
    let r = s.c.restore(&s.info, &mut s.seq, &b, RestoreOptions::default(), &mut no_progress()).unwrap();
    assert_eq!(r.macros_slots, [2, 5]);
    assert_eq!(s.c.backup(&s.info, &mut s.seq).unwrap().to_bytes(), file);
}

/// A file of format 2 (no macros): the restore leaves the pad's macros,
/// and says so. A pad with no `Cap::Macros` refuses a file with macros
/// before it sends anything.
#[test]
fn a_file_with_no_macros_leaves_them_and_a_pad_with_no_macros_refuses_them() {
    let ch = boot();
    let mut s = session(&ch);
    s.configure();
    let fireball = fixture("macros-fireball.cbor");
    s.put_macros_save(2, &fireball);
    let b = s.c.backup(&s.info, &mut s.seq).unwrap();

    // The same config as format 1 or 2: no macros sections, and the file
    // says nothing about the macros.
    let old: Vec<_> = b.sections.iter().filter(|x| !matches!(x.section, SectionRef::Macros(_))).cloned().collect();
    let mut old = Backup::new(&b.board, &b.model_id, b.model_hash, &b.build_id, old);
    old.holds_macros = false;
    let old = Backup::from_bytes(&old.to_bytes()).unwrap();
    assert!(old.format() < padii_client::backup::FORMAT);
    s.put_macros_save(5, &fireball);
    let r = s.c.restore(&s.info, &mut s.seq, &old, RestoreOptions::default(), &mut no_progress()).unwrap();
    assert!(r.macros_left);
    assert!(r.macros_slots.is_empty());
    assert_eq!(s.macros(2), fireball);
    assert_eq!(s.macros(5), fireball, "kept, not removed");

    // A pad with no macros (an older firmware): refused, nothing sent.
    let mut info = s.info.clone();
    info.caps.retain(|&c| c != padii_proto::msg::Cap::Macros as u16);
    let before = s.hash();
    let e = s.c.restore(&info, &mut s.seq, &b, RestoreOptions::default(), &mut no_progress()).unwrap_err();
    assert!(matches!(e, RestoreError::NoMacros), "{e}");
    assert_eq!(e.flash(), FlashState::Old);
    assert_eq!(s.hash(), before, "nothing was written");
}

/// A slot that the file does not hold loses its macros with its
/// `ClearProfile` (a third unsaved section in the plan).
#[test]
fn a_cleared_slot_loses_its_macros() {
    let ch = boot();
    let mut s = session(&ch);
    let b = s.c.backup(&s.info, &mut s.seq).unwrap(); // the factory config
    s.configure();
    let fireball = fixture("macros-fireball.cbor");
    s.put_macros_save(5, &fireball);
    let r = s.c.restore(&s.info, &mut s.seq, &b, RestoreOptions::default(), &mut no_progress()).unwrap();
    assert_eq!(r.cleared_profiles, [2, 5]);
    assert!(s.macros(5).is_empty());
    s.c.revert(&s.info, &mut s.seq).unwrap();
    assert!(s.macros(5).is_empty(), "from the flash");
    assert_eq!(s.hash(), b.config_hash);
}
