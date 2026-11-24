//! The variants' samples (2026-11-11): split from `mod.rs`.

use super::{Sample, hello_reply, rep, req};
use padii_config::*;
use padii_proto::*;

/// The variants on the channel (2026-11-11, capability `Variants`): the
/// section, the list, the pick, and the fields of `Hello` and `Status`.
pub(super) fn variant_samples() -> Vec<Sample> {
    let scorpion: &'static [u8] = Box::leak(variant_scorpion().into_boxed_slice());
    let use_ = VariantUse { used: 2_150, capacity: 122_820, largest: 1024, count: 2 };
    let mut entries = List::new();
    entries.push(VariantEntry { id: 7, len: 45, hash: crc::crc32(scorpion) }).unwrap();
    entries.push(VariantEntry { id: 200, len: 1024, hash: 0x1234_5678 }).unwrap();
    let hello = HelloReply {
        capabilities: hello_reply().capabilities.with_cap(Cap::Macros).with_cap(Cap::Variants),
        name_len: PROFILE_NAME_LEN as u8,
        profile_name: Some(NameLimit { chars: 24, bytes: 96 }),
        variant_name: Some(NameLimit { chars: 20, bytes: 80 }),
        macro_name_len: Some(12),
        variant_short_len: Some(6),
        ..hello_reply()
    };
    vec![
        req("put-variant", Request::Put(Put { section: SectionRef::Variant(7), offset: 0, bytes: scorpion })),
        req("put-variant-delete", Request::Put(Put { section: SectionRef::Variant(200), offset: 0, bytes: &[] })),
        req("get-section-variant", Request::GetSection(GetSection { section: SectionRef::Variant(7), offset: 0 })),
        req("list-variants", Request::ListVariants(ListVariants { first: 0 })),
        rep("list-variants", Reply::ListVariants(VariantList { entries, next: None, storage: Some(use_) })),
        rep(
            "list-variants-empty",
            Reply::ListVariants(VariantList { entries: List::new(), next: None, storage: None }),
        ),
        req("select-variant", Request::SelectVariant(SelectVariant { id: Some(7) })),
        req("select-variant-none", Request::SelectVariant(SelectVariant { id: None })),
        rep(
            "select-variant",
            Reply::Done {
                to: envelope::id::SELECT_VARIANT,
                done: Done { effect: Some(Effect::Live), ..Done::default() },
            },
        ),
        rep("hello-variants", Reply::Hello(hello)),
        rep(
            "status-variants",
            Reply::Status(StatusReply {
                mode: Some(InputMode::XInput),
                profile: 2,
                flags: 0,
                uptime_ms: 60_000,
                config_gen: 9,
                profiles_gen: 3,
                last_result: 0,
                event_seq: 0,
                unsaved_profiles: Some(0),
                unsaved_presets: Some(0),
                next_mode: Some(InputMode::XInput),
                default_mode: Some(InputMode::XInput),
                presets_gen: Some(0),
                channel_gen: Some(9),
                game_labels_hash: None,
                game_screen_hash: None,
                game_splash_hash: None,
                game_macros_hash: None,
                storage: None,
                variant: Some(7),
                variant_hash: Some(crc::crc32(scorpion)),
                variants: Some(use_),
            }),
        ),
    ]
}

/// A variant (padii-config's FIELDS.md, "Variant", 2026-11-11), by hand
/// from RFC 8949: "UMK3 Scorpion", short "Scorp", macro 0 "Spear" (Back,
/// Back + West, 17 ms each).
pub fn variant_scorpion() -> Vec<u8> {
    let mut v = vec![0xA4, 0x00, 0x01, 0x01, 0x6D];
    v.extend_from_slice(b"UMK3 Scorpion");
    v.extend_from_slice(&[0x02, 0x65]);
    v.extend_from_slice(b"Scorp");
    #[rustfmt::skip]
    v.extend_from_slice(&[
        0x03, 0x81,             // 3: array of 1
        0xA2, 0x00, 0x82,       // {0: array of 2 steps
        0x83, 0x00, 0x04, 0x11, //   [0, left, 17]
        0x83, 0x04, 0x04, 0x11, //   [west, left, 17]
        0x03, 0x65,             //  3: name, 5 bytes}
    ]);
    v.extend_from_slice(b"Spear");
    v
}

/// A variant with a key map overlay and no macro (2026-11-24, capability
/// `VariantLayouts`), from the CDDL: "SF6 Modern"; the map puts north on
/// B1 (key 4) and nothing on R2 (key 6); the shift layer puts macro 0 on
/// B2 (key 5).
pub fn variant_layout() -> Vec<u8> {
    let mut v = vec![0xA5, 0x00, 0x01, 0x01, 0x6A];
    v.extend_from_slice(b"SF6 Modern");
    #[rustfmt::skip]
    v.extend_from_slice(&[
        0x03, 0x80,             // 3: no macro
        0x04, 0xA2,             // 4: map, 2 keys
        0x04, 0x82, 0x01, 0x03, //   B1: [1, north]
        0x06, 0x81, 0x00,       //   R2: [0], nothing
        0x05, 0xA1,             // 5: shift, 1 key
        0x05, 0x82, 0x0B, 0x00, //   B2: [11, 0], macro 0
    ]);
    v
}
