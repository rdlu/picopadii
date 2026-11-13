//! The secrets on the channel (2026-11-04; `channel/secret.rs`): put,
//! status, erase on padii-store's mock flash, with made-up bytes (never a
//! real key). The secret is not config: no `config_gen`, no unsaved
//! mark, no section; no reply has its bytes; a factory reset erases it.
//!
//! With `--no-default-features` (the default firmware's channel), the
//! three requests answer `500` and Hello does not list `Secrets`.
mod pad;

use pad::*;

#[cfg(feature = "xsm3")]
mod with_secrets {
    use super::*;
    use pad_rp_host_tests::channel::secret::{self, SignerStats};
    use padii_proto::secret::{EraseSecret, PutSecret, SecretKind, SecretStatus, SecretStatusReply, XSM3_LEN};

    /// Made-up bytes: 0, 1, 2, … 255, 0, 1, …
    fn made_up() -> Vec<u8> {
        (0..XSM3_LEN).map(|i| i as u8).collect()
    }

    fn put(bytes: &[u8]) -> Request<'_> {
        Request::PutSecret(PutSecret { kind: Some(SecretKind::Xsm3), bytes })
    }

    fn status_of(pad: &mut Pad<'_>, t: u32, seq: u16) -> SecretStatusReply {
        let f = pad.request(t, seq, &Request::SecretStatus(SecretStatus { kind: Some(SecretKind::Xsm3) }));
        match reply(&f) {
            Reply::SecretStatus(s) => s,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn put_status_erase() {
        let mut flash = MockFlash::new();
        let mut pad = Pad::boot(&mut flash);
        let t = pad.hello();
        let f = pad.ep0_in(Ep0Op::Hello(Hello { nonce: 1 })).unwrap();
        let Reply::Hello(h) = reply(&f) else { panic!() };
        assert!(h.capabilities.has(Cap::Secrets));
        let before = pad.status();
        let s = status_of(&mut pad, t, 1);
        assert_eq!((s.kind, s.stored, s.crc, s.in_use), (Some(SecretKind::Xsm3), false, None, false));
        let bytes = made_up();
        let d = pad.done(t, 2, &put(&bytes));
        assert_eq!((d.effect, d.config_gen), (Some(Effect::Live), None));
        let s = status_of(&mut pad, t, 3);
        assert!(s.stored);
        assert_eq!(s.crc, Some(padii_proto::crc32(&bytes)));
        // In the flash under its key, outside the config.
        let mut buf = [0u8; 1024];
        let key = secret::store_key(SecretKind::Xsm3);
        assert_eq!(key, 0x0100);
        let n = block_on(pad.flash.0.load(key, &mut buf)).unwrap();
        assert_eq!(n.map(|n| &buf[..n]), Some(&bytes[..]));
        // Not a config change: no new config_gen, no unsaved mark.
        let after = pad.status();
        assert_eq!(after.config_gen, before.config_gen);
        assert_eq!(after.flags & status_flags::UNSAVED, 0);
        assert!(pad.pcs.is_empty(), "no banner: {:?}", pad.pcs);
        // A second put replaces it.
        let other: Vec<u8> = bytes.iter().map(|b| b ^ 0xFF).collect();
        pad.done(t, 4, &put(&other));
        assert_eq!(status_of(&mut pad, t, 5).crc, Some(padii_proto::crc32(&other)));
        // Erase, and erase again: not an error.
        let erase = Request::EraseSecret(EraseSecret { kind: Some(SecretKind::Xsm3) });
        assert_eq!(pad.done(t, 6, &erase).effect, Some(Effect::Live));
        assert!(!status_of(&mut pad, t, 7).stored);
        pad.done(t, 8, &erase);
        assert_eq!(block_on(pad.flash.0.load(key, &mut buf)).unwrap(), None);
    }

    #[test]
    fn a_wrong_length_or_kind_is_refused() {
        let mut flash = MockFlash::new();
        let mut pad = Pad::boot(&mut flash);
        let t = pad.hello();
        let bytes = made_up();
        for (seq, len) in [(1, XSM3_LEN - 1), (2, 0), (3, XSM3_LEN + 1)] {
            let long: Vec<u8> = (0..len).map(|i| i as u8).collect();
            assert_eq!(code(&pad.error(t, seq, &put(&long))), Code::BadLength, "{len} bytes");
        }
        // A kind the pad does not know reads as `None`.
        let unknown = Request::PutSecret(PutSecret { kind: None, bytes: &bytes });
        assert_eq!(code(&pad.error(t, 4, &unknown)), Code::UnknownCode);
        let unknown = Request::SecretStatus(SecretStatus { kind: None });
        assert_eq!(code(&pad.error(t, 5, &unknown)), Code::UnknownCode);
        assert!(!status_of(&mut pad, t, 6).stored, "nothing stored");
    }

    /// No reply holds the bytes: not the status, not a section, not the
    /// config backup's reads.
    #[test]
    fn no_reply_has_the_bytes() {
        let mut flash = MockFlash::new();
        let mut pad = Pad::boot(&mut flash);
        let t = pad.hello();
        // A pattern that no other reply has by chance.
        let bytes: Vec<u8> = (0..XSM3_LEN).map(|i| (i as u8).wrapping_mul(37) ^ 0xA5).collect();
        let put_reply = pad.request(t, 1, &put(&bytes));
        let mut replies = vec![put_reply, pad.request(t, 2, &Request::SecretStatus(SecretStatus::default()))];
        let mut seq = 2;
        for s in [SectionRef::Global, SectionRef::ModelId, SectionRef::Profile(0), SectionRef::ProfileMeta(0)] {
            replies.push(pad.section(t, &mut seq, s));
        }
        for op in [Ep0Op::Status, Ep0Op::ListProfiles(ListProfiles { first: 0 }), Ep0Op::InputState] {
            replies.push(pad.ep0_in(op).unwrap());
        }
        for r in &replies {
            for w in bytes.windows(8) {
                assert!(!r.windows(8).any(|x| x == w), "a reply has 8 bytes of the secret");
            }
        }
    }

    /// The factory reset formats the store: the secret goes too.
    #[test]
    fn a_factory_reset_erases_it() {
        let mut flash = MockFlash::new();
        let mut pad = Pad::boot(&mut flash);
        let t = pad.hello();
        pad.done(t, 1, &put(&made_up()));
        let e = pad.error(t, 2, &Request::FactoryReset(FactoryReset { confirm_token: None }));
        pad.done(t, 3, &Request::FactoryReset(FactoryReset { confirm_token: e.confirm_token }));
        assert!(!status_of(&mut pad, t, 4).stored);
    }

    /// `Revert` and `Save` do not touch it.
    #[test]
    fn revert_and_save_keep_it() {
        let mut flash = MockFlash::new();
        let mut pad = Pad::boot(&mut flash);
        let t = pad.hello();
        let bytes = made_up();
        pad.done(t, 1, &put(&bytes));
        pad.done(t, 2, &Request::Revert(Revert {}));
        pad.done(t, 3, &Request::Save(Save { force: None }));
        assert_eq!(status_of(&mut pad, t, 4).crc, Some(padii_proto::crc32(&bytes)));
    }

    /// The signer's counts that the firmware copies in show in the reply.
    #[test]
    fn the_status_has_the_signers_counts() {
        let mut flash = MockFlash::new();
        let mut pad = Pad::boot(&mut flash);
        let t = pad.hello();
        let stats =
            SignerStats { in_use: true, answered: 9, refused: 2, last_refusal: Some(3), longest_us: Some(6100) };
        pad.svc.set_signer(stats);
        let s = status_of(&mut pad, t, 1);
        assert_eq!((s.in_use, s.answered, s.refused, s.last_refusal, s.longest_us), (true, 9, 2, Some(3), Some(6100)));
    }

    /// A value of another length in the store (a broken one) is not a
    /// secret.
    #[test]
    fn a_stored_value_of_another_length_is_none() {
        let mut flash = MockFlash::new();
        let mut pad = Pad::boot(&mut flash);
        let key = secret::store_key(SecretKind::Xsm3);
        block_on(pad.flash.0.store(key, &[1, 2, 3])).unwrap();
        let mut buf = [0u8; secret::MAX_SECRET_LEN];
        assert_eq!(block_on(secret::load(&mut pad.flash, SecretKind::Xsm3, &mut buf)).unwrap(), None);
        let t = pad.hello();
        assert!(!status_of(&mut pad, t, 1).stored);
    }
}

/// The default firmware: no capability, `500` for each request.
#[cfg(not(feature = "xsm3"))]
#[test]
fn the_default_build_has_no_secrets() {
    use padii_proto::secret::{EraseSecret, PutSecret, SecretKind, SecretStatus};
    let mut flash = MockFlash::new();
    let mut pad = Pad::boot(&mut flash);
    let t = pad.hello();
    let f = pad.ep0_in(Ep0Op::Hello(Hello { nonce: 1 })).unwrap();
    let Reply::Hello(h) = reply(&f) else { panic!() };
    assert!(!h.capabilities.has(Cap::Secrets));
    let bytes = [0u8; padii_proto::secret::XSM3_LEN];
    for (seq, req) in [
        (1, Request::PutSecret(PutSecret { kind: Some(SecretKind::Xsm3), bytes: &bytes })),
        (2, Request::EraseSecret(EraseSecret { kind: Some(SecretKind::Xsm3) })),
        (3, Request::SecretStatus(SecretStatus { kind: Some(SecretKind::Xsm3) })),
    ] {
        assert_eq!(code(&pad.error(t, seq, &req)), Code::NotSupported, "{req:?}");
    }
}
