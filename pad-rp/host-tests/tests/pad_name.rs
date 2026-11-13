//! The pad's name in `Hello` (2026-11-02): the default name at boot, the
//! set name after an `Apply` of the global section with no restart, the
//! default again after a `Revert`, and the saved name at the next boot.
mod pad;

use pad::*;

/// The Hello reply's name, read on EP0 as a host reads it.
fn hello_name(pad: &mut Pad<'_>) -> Option<String> {
    let f = pad.ep0_in(Ep0Op::Hello(Hello { nonce: 9 })).unwrap();
    let Reply::Hello(h) = reply(&f) else { panic!("not a Hello reply") };
    h.name.map(str::to_string)
}

/// The global record of a fresh pad with `name` set (field 19).
fn global_named(name: &str) -> Vec<u8> {
    let rec = GlobalRecord { name: WireText::new(name), ..factory_global(&MODEL).to_record() };
    let mut b = [0u8; MAX_SECTION_LEN];
    let n = encode_section(&rec, &mut b).unwrap();
    b[..n].to_vec()
}

#[test]
fn a_rename_shows_in_hello_at_once() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    // The test pad's uid is 01 02 … 08: CRC-16/CCITT-FALSE 0x4792
    // (padii-config's tests/pad_name.rs).
    assert_eq!(MODEL.name, "Haute42 S16");
    assert_eq!(hello_name(&mut pad).as_deref(), Some("Haute42 S16 4792"));
    let t = pad.hello();
    let mut seq = 0;
    let g = global_named("Pad do Rodrigo");
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Global, &g)], false);
    assert!(matches!(reply(&f), Reply::Done { .. }), "{:?}", reply(&f));
    assert_eq!(hello_name(&mut pad).as_deref(), Some("Pad do Rodrigo"));
    // A Hello reply is the same for every client: the new client's too.
    pad.hello();
    assert_eq!(hello_name(&mut pad).as_deref(), Some("Pad do Rodrigo"));
    seq += 1;
    pad.done(t, seq, &Request::Revert(Revert {}));
    assert_eq!(hello_name(&mut pad).as_deref(), Some("Haute42 S16 4792"));
}

#[test]
fn a_saved_name_is_there_at_the_next_boot() {
    let mut flash = MockFlash::new();
    {
        let mut pad = Pad::boot(&mut flash);
        let t = pad.hello();
        let mut seq = 0;
        pad.transaction(t, &mut seq, &[(SectionRef::Global, &global_named("Arcade"))], false);
        seq += 1;
        pad.done(t, seq, &Request::Save(Save { force: None }));
    }
    let mut pad = Pad::boot(&mut flash);
    assert_eq!(pad.cfg.global.name, "Arcade");
    assert_eq!(hello_name(&mut pad).as_deref(), Some("Arcade"));
    // A global write without the field clears it (a write replaces the
    // section): the default name again.
    let t = pad.hello();
    let mut seq = 0;
    let rec = factory_global(&MODEL).to_record();
    let mut b = [0u8; MAX_SECTION_LEN];
    let n = encode_section(&rec, &mut b).unwrap();
    pad.transaction(t, &mut seq, &[(SectionRef::Global, &b[..n])], false);
    assert_eq!(hello_name(&mut pad).as_deref(), Some("Haute42 S16 4792"));
}

/// A name of 25 bytes: `Apply` refuses it (204) and the name stays.
#[test]
fn a_long_name_is_refused() {
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let mut seq = 0;
    // {19: 25 × "x"}: a hand-made section.
    let mut g = vec![0xA1, 0x13, 0x78, 25];
    g.extend_from_slice(&[b'x'; 25]);
    let f = pad.transaction(t, &mut seq, &[(SectionRef::Global, &g)], false);
    assert_eq!(code(&error_of(&f)), Code::TooLong);
    assert_eq!(hello_name(&mut pad).as_deref(), Some("Haute42 S16 4792"));
}
