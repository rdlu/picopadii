//! One sample of every message, request and reply: the golden fixtures
//! are their bytes, and the CDDL test checks each against the spec.
#![allow(dead_code, reason = "each test file uses only part of it")]

use padii_boards::haute42_cosmox::{BOARD, S16, keys};
use padii_config::*;
use padii_proto::error::Code;
use padii_proto::frame::Header;
use padii_proto::*;
use std::path::PathBuf;

mod variants;
use variants::variant_samples;
pub use variants::{variant_layout, variant_scorpion};

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

pub fn text<const N: usize>(s: &str) -> WireText<N> {
    WireText::new(s).unwrap()
}

/// The CDDL rule a fixture must match.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rule {
    Request,
    Reply,
    ModelData,
    /// padii-config's `LedPresetRecord`: the bytes of `SectionRef::LedPreset`.
    LedPreset,
    /// padii-config's `LabelsRecord`: the bytes of `SectionRef::Labels`.
    Labels,
    /// padii-config's `ScreenRecord`: the bytes of `SectionRef::Screen`.
    Screen,
    /// padii-config's `MacrosRecord`: the bytes of `SectionRef::Macros`.
    Macros,
    /// padii-config's `VariantRecord`: the bytes of `SectionRef::Variant`
    /// (2026-11-11).
    Variant,
}

impl Rule {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Request => "request",
            Self::Reply => "reply",
            Self::ModelData => "model-data",
            Self::LedPreset => "led-preset",
            Self::Labels => "labels-section",
            Self::Screen => "screen-section",
            Self::Macros => "macros-section",
            Self::Variant => "variant-section",
        }
    }

    /// A message (request or reply), not the bytes of a section.
    pub const fn is_message(self) -> bool {
        matches!(self, Self::Request | Self::Reply)
    }
}

/// The CDDL rule of each request's body. An exhaustive match: a new
/// request does not build until it has a rule (and a sample below).
pub fn request_rule(r: &Request) -> &'static str {
    match r {
        Request::Hello(_) => "hello",
        Request::Status(_) => "status",
        Request::ListProfiles(_) => "list-profiles",
        Request::Events(_) => "events",
        Request::InputState(_) => "input-state",
        Request::GetSection(_) => "get-section",
        Request::Begin(_) => "begin",
        Request::Put(_) => "put",
        Request::Apply(_) => "apply",
        Request::Save(_) => "save",
        Request::Revert(_) => "revert",
        Request::ClearProfile(_) => "clear-profile",
        Request::SetProfileMeta(_) => "set-profile-meta",
        Request::SetProfile(_) => "set-profile",
        Request::ClearGameSlot(_) => "clear-game-slot",
        Request::SetMode(_) => "set-mode",
        Request::Restart(_) => "restart",
        Request::FactoryReset(_) => "factory-reset",
        Request::ClearLedPreset(_) => "clear-led-preset",
        Request::ListLedPresets(_) => "list-led-presets",
        Request::ListChoices(_) => "list-choices",
        Request::PutSecret(_) => "put-secret",
        Request::EraseSecret(_) => "erase-secret",
        Request::SecretStatus(_) => "secret-status",
        Request::HostPort(_) => "host-port",
        Request::HostSend(_) => "host-send",
        Request::HostControl(_) => "host-control",
        Request::HostSwitch(_) => "host-switch",
        Request::GetCapture(_) => "get-capture",
        Request::ClearCapture(_) => "clear-capture",
        Request::ArmCapture(_) => "arm-capture",
        Request::ListVariants(_) => "list-variants",
        Request::SelectVariant(_) => "select-variant",
        Request::RelayDelay(_) => "relay-delay",
    }
}

pub fn reply_rule(r: &Reply) -> &'static str {
    match r {
        Reply::Error(_) => "error",
        Reply::Hello(_) => "hello-reply",
        Reply::Status(_) => "status-reply",
        Reply::ListProfiles(_) => "profile-list",
        Reply::Events(_) => "event-batch",
        Reply::InputState(_) => "input-state-reply",
        Reply::GetSection(_) => "section-data",
        Reply::ListLedPresets(_) => "led-preset-list",
        Reply::ListChoices(_) => "choice-list",
        Reply::SecretStatus(_) => "secret-status-reply",
        Reply::HostPort(_) => "host-port-reply",
        Reply::HostSend(_) => "host-send-reply",
        Reply::HostControl(_) => "host-control-reply",
        Reply::HostSwitch(_) => "host-switch-reply",
        Reply::GetCapture(_) => "capture-data",
        Reply::ListVariants(_) => "variant-list",
        Reply::RelayDelay(_) => "relay-delay-reply",
        Reply::Done { .. } => "done",
    }
}

/// The Rust types of the messages and their parts, with their CDDL rule:
/// the CDDL must name each.
pub const TYPES: &[(&str, &str)] = &[
    ("Hello", "hello-body"),
    ("Status", "status-body"),
    ("ListProfiles", "list-profiles-body"),
    ("Events", "events-body"),
    ("InputState", "input-state-body"),
    ("GetSection", "get-section-body"),
    ("Begin", "begin-body"),
    ("Put", "put-body"),
    ("Apply", "apply-body"),
    ("Save", "save-body"),
    ("Revert", "revert-body"),
    ("ClearProfile", "clear-profile-body"),
    ("SetProfileMeta", "set-profile-meta-body"),
    ("SetProfile", "set-profile-body"),
    ("ClearGameSlot", "clear-game-slot-body"),
    ("SetMode", "set-mode-body"),
    ("Restart", "restart-body"),
    ("FactoryReset", "factory-reset-body"),
    ("ClearLedPreset", "clear-led-preset-body"),
    ("ListLedPresets", "list-led-presets-body"),
    ("ListChoices", "list-choices-body"),
    ("PutSecret", "put-secret-body"),
    ("EraseSecret", "erase-secret-body"),
    ("SecretStatus", "secret-status-body"),
    ("SecretStatusReply", "secret-status-reply-body"),
    ("SecretKind", "secret-kind"),
    ("HostPort", "host-port-body"),
    ("HostPortReply", "host-port-reply-body"),
    ("HostInterface", "host-interface"),
    ("HostSpeed", "host-speed"),
    ("HostFailure", "host-failure"),
    ("HostSend", "host-send-body"),
    ("HostSendReply", "host-send-reply-body"),
    ("HostSendResult", "host-send-result"),
    ("HostControl", "host-control-body"),
    ("HostControlReply", "host-control-reply-body"),
    ("HostControlResult", "host-control-result"),
    ("HostSwitch", "host-switch-body"),
    ("HostSwitchReply", "host-switch-reply-body"),
    ("SwitchState", "switch-state"),
    ("SwitchStop", "switch-stop"),
    ("GetCapture", "get-capture-body"),
    ("CaptureData", "capture-data-body"),
    ("ClearCapture", "clear-capture-body"),
    ("ArmCapture", "arm-capture-body"),
    ("ListVariants", "list-variants-body"),
    ("VariantList", "variant-list-body"),
    ("VariantEntry", "variant-entry"),
    ("VariantUse", "variant-use"),
    ("SelectVariant", "select-variant-body"),
    ("RelayDelay", "relay-delay-body"),
    ("RelayDelayReply", "relay-delay-reply-body"),
    ("Delays", "delays"),
    ("NameLimit", "name-limit"),
    ("HostRelay", "host-relay"),
    ("HostTrace", "host-trace"),
    ("HostStep", "host-step"),
    ("HostStepKind", "host-step-kind"),
    ("HostLine", "host-line"),
    ("HostStage", "host-stage"),
    ("HostAnswer", "host-answer"),
    ("HostEvent", "host-event"),
    ("HostEventKind", "host-event-kind"),
    ("Error", "error-body"),
    ("HelloReply", "hello-reply-body"),
    ("HelloHead", "hello-head-body"),
    ("StatusReply", "status-reply-body"),
    ("ProfileList", "profile-list-body"),
    ("ProfileEntry", "profile-entry"),
    ("EventBatch", "event-batch-body"),
    ("Event", "event"),
    ("EventKind", "event-kind"),
    ("InputEdge", "input-edge"),
    ("InputStateReply", "input-state-reply-body"),
    ("SectionData", "section-data-body"),
    ("LedPresetList", "led-preset-list-body"),
    ("LedPresetEntry", "led-preset-entry"),
    ("ChoiceList", "choice-list-body"),
    ("ChoiceEntry", "choice-entry"),
    ("SectionRef", "section-ref"),
    ("Done", "done-body"),
    ("SlotHash", "slot-hash"),
    ("Effect", "effect"),
    ("RestartTarget", "restart-target"),
    ("CapSet", "capabilities"),
    ("ModelData", "model-data"),
    ("KeyData", "key-data"),
    ("LabelsData", "labels"),
    ("Source", "source"),
    ("FaceCode", "face"),
    ("SizeCode", "size"),
    ("Name", "name"),
    ("FieldPath", "field-path"),
    ("InputMode", "input-mode"),
    ("KeyAction", "key-action"),
    ("LedEffect", "led-effect"),
    ("ColourSet", "colour-set"),
    ("EffectSpeed", "effect-speed"),
    ("LedColours", "led-colours"),
    ("OldLedCode", "old-led-code"),
    ("OldLedRef", "old-led-ref"),
    ("OldLedSetting", "old-led-setting"),
    ("RumbleLeds", "rumble-leds"),
    ("BlinkBy", "blink-by"),
    ("RumbleEffect", "rumble-effect"),
    ("SolidColour", "solid-colour"),
    ("RumbleRecord", "rumble-record"),
    ("Rgb", "rgb"),
    ("LedPresetRecord", "led-preset"),
];

pub struct Sample {
    pub name: String,
    pub rule: Rule,
    pub bytes: Vec<u8>,
}

fn req(name: &str, r: Request) -> Sample {
    let mut buf = [0u8; 1024];
    let n = r.encode(&mut buf).unwrap();
    Sample { name: format!("{:02}-{name}.req.cbor", r.id()), rule: Rule::Request, bytes: buf[..n].to_vec() }
}

fn rep(name: &str, r: Reply) -> Sample {
    let mut buf = [0u8; 1024];
    let n = r.encode(&mut buf).unwrap();
    Sample { name: format!("{:02}-{name}.rep.cbor", r.id()), rule: Rule::Reply, bytes: buf[..n].to_vec() }
}

pub fn factory_profile_bytes() -> Vec<u8> {
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(&factory_default(&S16).to_record(), &mut buf).unwrap();
    buf[..n].to_vec()
}

/// The custom LED preset of padii-config's `led-preset-s16.cbor` fixture
/// (the golden test checks they are the same bytes).
/// A made-up secret of `kind`'s length: bytes 0, 1, 2, … (mod 256).
/// Never a real key: the tests and fixtures hold no key material.
pub fn made_up_secret(kind: SecretKind) -> Vec<u8> {
    (0..kind.byte_len()).map(|i| i as u8).collect()
}

pub fn led_preset_bytes() -> Vec<u8> {
    let mut colours = KeyMap::new();
    for (k, c) in [
        (keys::B1, Rgb::new(0, 0, 255)),
        (keys::B2, Rgb::new(255, 0, 0)),
        (keys::B3, Rgb::new(0, 255, 0)),
        (keys::B4, Rgb::new(255, 255, 0)),
        (keys::R1, Rgb::new(255, 0, 255)),
        (keys::L1, Rgb::new(0, 255, 255)),
    ] {
        colours.set(k, c).unwrap();
    }
    let p = LedPreset {
        name: "Arcade".try_into().unwrap(),
        colours,
        pressed: Some(Rgb::new(255, 255, 255)),
        // Written before M3's split (fields 3 and 4): the fixture stays.
        old_effect: Some(EffectSpeed::STATIC),
    };
    let mut buf = [0u8; MAX_SECTION_LEN];
    let n = encode_section(&p.to_record(), &mut buf).unwrap();
    buf[..n].to_vec()
}

/// The game screen's labels of Silksong (design §6.8.8, the examples):
/// the flow, an Xbox layout's inputs, and Map and Pause in the history
/// only. Made from the design, not from a pad.
pub fn labels_silksong_bytes() -> Vec<u8> {
    use padii_config::images::{ActionPlace::*, ActionRecord, button_input};
    let b = |x: Button| Some(button_input(x));
    let mut actions = heapless::Vec::new();
    for a in [
        ActionRecord::new(b(Button::South), Flow, "JUMP", "Jump"),
        ActionRecord::new(b(Button::West), Flow, "ATK", "Attack"),
        ActionRecord::new(b(Button::Tr2), Flow, "DASH", "Dash / Sprint"),
        ActionRecord::new(b(Button::North), Flow, "BIND", "Bind"),
        ActionRecord::new(b(Button::Tr), Flow, "TOOL", "Tool/Silk Skill"),
        ActionRecord::new(b(Button::Tl2), Flow, "HARP", "Harpoon"),
        ActionRecord::new(b(Button::Tl), Flow, "NDLN", "Needolin"),
        ActionRecord::new(b(Button::Select), HistoryOnly, "", "Map"),
        ActionRecord::new(b(Button::Start), HistoryOnly, "", "Pause"),
    ] {
        actions.push(a).unwrap();
    }
    let r = LabelsRecord { schema: Some(1), font: None, actions };
    let mut buf = [0u8; 1024];
    let n = padii_config::images::encode_labels(&r, &mut buf).unwrap();
    buf[..n].to_vec()
}

/// Street Fighter 6, classic controls, in Cozette at positions (two rows
/// of four boxes, 27 × 12 each): Drive Impact and Drive Parry have no
/// input of their own. The D-pad's down gives a history-only action.
pub fn labels_sf6_bytes() -> Vec<u8> {
    use padii_config::images::{ActionPlace::*, ActionRecord, button_input, dpad_input};
    let b = |x: Button| Some(button_input(x));
    let mut actions = heapless::Vec::new();
    for a in [
        ActionRecord::new(b(Button::West), At { x: 10, y: 5 }, "LP", "Light Punch"),
        ActionRecord::new(b(Button::North), At { x: 37, y: 5 }, "MP", "Medium Punch"),
        ActionRecord::new(b(Button::Tr), At { x: 64, y: 5 }, "HP", "Heavy Punch"),
        ActionRecord::new(None, At { x: 91, y: 5 }, "DI", "Drive Impact"),
        ActionRecord::new(b(Button::South), At { x: 10, y: 17 }, "LK", "Light Kick"),
        ActionRecord::new(b(Button::East), At { x: 37, y: 17 }, "MK", "Medium Kick"),
        ActionRecord::new(b(Button::Tr2), At { x: 64, y: 17 }, "HK", "Heavy Kick"),
        ActionRecord::new(None, At { x: 91, y: 17 }, "PARR", "Drive Parry"),
        ActionRecord::new(Some(dpad_input(Direction::Down)), HistoryOnly, "", "Crouch"),
    ] {
        actions.push(a).unwrap();
    }
    let r = LabelsRecord { schema: Some(1), font: Some(3), actions };
    let mut buf = [0u8; 1024];
    let n = padii_config::images::encode_labels(&r, &mut buf).unwrap();
    buf[..n].to_vec()
}

/// A game screen section: a made-up 10 × 10 frame, an 8 × 8 cross and a
/// 64 × 32 logo of stripes (not game art).
pub fn screen_bytes() -> Vec<u8> {
    let icon_10: Vec<u8> = (0..20).map(|i| if i % 10 == 0 || i % 10 == 9 { 0xFF } else { 0x01 }).collect();
    let icon_8 = [0x81u8, 0x42, 0x24, 0x18, 0x18, 0x24, 0x42, 0x81];
    let logo: Vec<u8> = (0..256).map(|i| if (i / 8) % 2 == 0 { 0xFF } else { 0x00 }).collect();
    let r = ScreenRecord { schema: Some(1), icon_10: Some(&icon_10), icon_8: Some(&icon_8), zen_logo: Some(&logo) };
    let mut buf = [0u8; 512];
    let n = padii_config::images::encode_screen(&r, &mut buf).unwrap();
    buf[..n].to_vec()
}

pub fn model_data_bytes() -> Vec<u8> {
    let mut buf = [0u8; model::MAX_MODEL_DATA_LEN];
    let mut cur = minicbor::encode::write::Cursor::new(&mut buf[..]);
    minicbor::encode(ModelView::new(&BOARD, &S16), &mut cur).unwrap();
    let n = cur.position();
    buf[..n].to_vec()
}

pub fn hello_reply() -> HelloReply<'static> {
    HelloReply {
        magic: HELLO_MAGIC,
        major: MAJOR,
        minor: MINOR,
        nonce: 0x1234,
        token: 0xA1B2_C3D4,
        capabilities: Cap::ALL
            .iter()
            // Not in the default build: no config identity, no signer, no
            // host port (no host send). The game screen (2026-11-06) and
            // the macros (2026-11-10) are newer than this fixture.
            .filter(|c| {
                !matches!(
                    **c,
                    Cap::RestartConfigIdentity
                        | Cap::Secrets
                        | Cap::HostPort
                        | Cap::GameScreen
                        | Cap::HostSend
                        | Cap::HostControl
                        | Cap::HostSwitch
                        | Cap::Macros
                        | Cap::Capture
                        | Cap::CaptureArm
                        | Cap::Variants
                        | Cap::RelayDelay
                )
            })
            .fold(CapSet::new(), |s, c| s.with_cap(*c)),
        build_id: "059fcae+",
        board_uid: [0xE6, 0x61, 0x38, 0x52, 0x83, 0x2F, 0x1A, 0x2B],
        board: BOARD.id,
        board_name: BOARD.name,
        model_id: S16.id,
        model_hash: model_hash(&BOARD, &S16),
        key_count: S16.keys.len() as u8,
        modes: List::from_slice(&[
            InputMode::XInput,
            InputMode::Hid,
            InputMode::Keyboard,
            InputMode::Switch,
            InputMode::Learn,
        ]),
        slot_count: MAX_PROFILES as u8,
        name_len: NAME_LEN as u8,
        staging_len: 2048,
        led_preset_count: MAX_LED_PRESETS as u8,
        unsaved_sections: Some(16),
        staged_sections: Some(40),
        // The default name of this uid: CRC-16/CCITT-FALSE 0x2C6A
        // (padii-config's tests/pad_name.rs).
        name: Some("Haute42 S16 2C6A"),
        profile_name: None,
        variant_name: None,
        macro_name_len: None,
        variant_short_len: None,
    }
}

/// Every message, at least once.
pub fn samples() -> Vec<Sample> {
    let profile = factory_profile_bytes();
    let profile: &'static [u8] = profile.leak();
    let model = model_data_bytes();
    let model: &'static [u8] = model.leak();
    let preset = led_preset_bytes();
    let preset: &'static [u8] = preset.leak();
    let section = SectionRef::Profile(0);
    let mut v = vec![
        // Direct reads.
        req("hello", Request::Hello(Hello { nonce: 0x1234 })),
        req("status", Request::Status(Status {})),
        req("list-profiles", Request::ListProfiles(ListProfiles { first: 0 })),
        req("events", Request::Events(Events { since: 300 })),
        req("input-state", Request::InputState(InputState {})),
        // Submit, then collect.
        req("get-section", Request::GetSection(GetSection { section: SectionRef::Model, offset: 448 })),
        req("begin", Request::Begin(Begin { expect_config_gen: 41 })),
        req("put", Request::Put(Put { section, offset: 0, bytes: &profile[..40] })),
        req("apply", Request::Apply(Apply { len: 40, crc: crc::crc32(&profile[..40]) })),
        req("save", Request::Save(Save { force: None })),
        req("revert", Request::Revert(Revert {})),
        req("clear-profile", Request::ClearProfile(ClearProfile { slot: 5 })),
        req(
            "set-profile-meta",
            Request::SetProfileMeta(SetProfileMeta {
                slot: 1,
                name: Some(text("Street Fighter 6")),
                enabled: Some(true),
            }),
        ),
        req("set-profile", Request::SetProfile(SetProfile { slot: 1, persist: false, confirm: None })),
        req("clear-game-slot", Request::ClearGameSlot(ClearGameSlot {})),
        req("set-mode", Request::SetMode(SetMode { mode: Some(InputMode::Hid), one_boot: true })),
        req("restart", Request::Restart(Restart { into: Some(RestartTarget::Pad) })),
        req("factory-reset", Request::FactoryReset(FactoryReset { confirm_token: Some(0x0BAD_CAFE) })),
        // Extra shapes.
        req("save-force", Request::Save(Save { force: Some(0x7777_0001) })),
        req("put-game-slot", Request::Put(Put { section: SectionRef::GameSlot, offset: 0, bytes: profile })),
        req("get-section-meta", Request::GetSection(GetSection { section: SectionRef::ProfileMeta(15), offset: 0 })),
        req("factory-reset-ask", Request::FactoryReset(FactoryReset { confirm_token: None })),
        // The LED presets (M2 part H).
        req("get-section-led-preset", Request::GetSection(GetSection { section: SectionRef::LedPreset(3), offset: 0 })),
        req("put-led-preset", Request::Put(Put { section: SectionRef::LedPreset(3), offset: 0, bytes: preset })),
        req("clear-led-preset", Request::ClearLedPreset(ClearLedPreset { slot: 3 })),
        req("list-led-presets", Request::ListLedPresets(ListLedPresets { first: 0 })),
        // The pad describes its choices (2026-10-29).
        req("list-choices", Request::ListChoices(ListChoices { kind: 0, first: 0 })),
        req("list-choices-colours", Request::ListChoices(ListChoices { kind: 1, first: 4 })),
        // The firmware side of part C: a switch that drops the unsaved
        // changes, confirmed with the token of a 307.
        req(
            "set-profile-confirm",
            Request::SetProfile(SetProfile { slot: 2, persist: false, confirm: Some(0x3070_0001) }),
        ),
    ];

    let mut entries = List::new();
    for (slot, name, enabled) in [(0u8, "Default", true), (1, "Street Fighter 6", true), (4, "Tekken", false)] {
        let hash = if slot == 0 { factory_default(&S16).content_hash() } else { 0x1000_0000 + slot as u32 };
        entries
            .push(ProfileEntry {
                slot,
                name: text(name),
                enabled,
                hash,
                labels_hash: None,
                screen_hash: None,
                splash_hash: None,
                macros_hash: None,
            })
            .unwrap();
    }
    let mut events = List::new();
    let down = |seq, t, key, action| Event {
        seq,
        time_us: t,
        kind: Some(EventKind::Input(InputEdge { key, down: true, action: Some(action), queued_us: Some(180) })),
    };
    events.push(down(300, 1_000_000, keys::B1.0, KeyAction::Button(Button::South))).unwrap();
    events
        .push(Event {
            seq: 301,
            time_us: 1_016_000,
            kind: Some(EventKind::Input(InputEdge {
                key: keys::B1.0,
                down: false,
                action: Some(KeyAction::Button(Button::South)),
                queued_us: None,
            })),
        })
        .unwrap();
    events.push(down(302, 1_020_000, keys::UP.0, KeyAction::Dpad(Direction::Up))).unwrap();
    events
        .push(Event {
            seq: 303,
            time_us: 1_030_000,
            kind: Some(EventKind::Input(InputEdge { key: keys::TURBO.0, down: true, action: None, queued_us: None })),
        })
        .unwrap();
    for (seq, kind) in [
        (304, EventKind::SystemLayer(true)),
        (305, EventKind::ProfileChanged(2)),
        (306, EventKind::ModeChanged(InputMode::Hid)),
        (307, EventKind::ConfigChanged(42)),
        (308, EventKind::GameSlotSet),
        (309, EventKind::GameSlotCleared),
        (310, EventKind::RestartPending),
    ] {
        events.push(Event { seq, time_us: 1_040_000 + seq as u32, kind: Some(kind) }).unwrap();
    }

    let mut ignored = List::new();
    ignored.push(text("profile[0].#9")).unwrap();
    let mut hashes = List::new();
    hashes.push(SlotHash { slot: 0, hash: factory_default(&S16).content_hash() }).unwrap();

    v.extend([
        rep("hello", Reply::Hello(hello_reply())),
        rep(
            "status",
            Reply::Status(StatusReply {
                mode: Some(InputMode::XInput),
                profile: 1,
                flags: status_flags::UNSAVED | status_flags::GAME_SLOT,
                uptime_ms: 3_600_000,
                config_gen: 42,
                profiles_gen: 7,
                last_result: 0,
                event_seq: 311,
                // A pad built before 2026-10-28: fields 8-13 not sent.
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
            }),
        ),
        // The fields of 2026-10-28: slots 1 and 2 and preset 0 unsaved,
        // the globals too, a one-boot Switch waits.
        rep(
            "status-sync",
            Reply::Status(StatusReply {
                mode: Some(InputMode::XInput),
                profile: 1,
                flags: status_flags::UNSAVED
                    | status_flags::RESTART_PENDING
                    | status_flags::UNSAVED_GLOBAL
                    | status_flags::ONE_BOOT,
                uptime_ms: 3_600_000,
                config_gen: 42,
                profiles_gen: 7,
                last_result: 0,
                event_seq: 0,
                unsaved_profiles: Some(0b110),
                unsaved_presets: Some(0b1),
                next_mode: Some(InputMode::Switch),
                default_mode: Some(InputMode::Hid),
                presets_gen: Some(3),
                channel_gen: Some(40),
                game_labels_hash: None,
                game_screen_hash: None,
                game_splash_hash: None,
                game_macros_hash: None,
                storage: None,
                variant: None,
                variant_hash: None,
                variants: None,
            }),
        ),
        rep("list-profiles", Reply::ListProfiles(ProfileList { entries, next: None })),
        rep("events", Reply::Events(EventBatch { events, next: 311, more: false })),
        rep(
            "input-state",
            Reply::InputState(InputStateReply {
                keys: 1 << keys::B1.0 | 1 << keys::UP.0,
                buttons: Button::South.buttons().0 as u64,
                dpad: Direction::Up.dpad().0,
                event_seq: 311,
            }),
        ),
        rep(
            "get-section",
            Reply::GetSection(SectionData {
                section: SectionRef::Model,
                offset: 448,
                total: model.len() as u16,
                bytes: &model[448..model.len().min(896)],
                crc: crc::crc32(model),
                config_gen: 42,
            }),
        ),
    ]);
    // Each request that changes something, with its Done.
    let done = |effect| Done { effect: Some(effect), ..Default::default() };
    v.extend([
        rep(
            "begin",
            Reply::Done { to: envelope::id::BEGIN, done: Done { config_gen: Some(41), ..Default::default() } },
        ),
        rep("put", Reply::Done { to: envelope::id::PUT, done: Done { staged: Some(40), ..Default::default() } }),
        rep(
            "apply",
            Reply::Done {
                to: envelope::id::APPLY,
                done: Done {
                    effect: Some(Effect::Live),
                    ignored: Some(ignored),
                    config_gen: Some(42),
                    profiles_gen: Some(8),
                    hashes: Some(hashes),
                    game_hash: None,
                    staged: None,
                    ignored_more: None,
                },
            },
        ),
        rep("save", Reply::Done { to: envelope::id::SAVE, done: done(Effect::Live) }),
        rep(
            "revert",
            Reply::Done { to: envelope::id::REVERT, done: Done { config_gen: Some(43), ..done(Effect::Live) } },
        ),
        rep(
            "clear-profile",
            Reply::Done {
                to: envelope::id::CLEAR_PROFILE,
                done: Done { config_gen: Some(44), profiles_gen: Some(9), ..done(Effect::Live) },
            },
        ),
        rep(
            "set-profile-meta",
            Reply::Done {
                to: envelope::id::SET_PROFILE_META,
                done: Done { config_gen: Some(45), profiles_gen: Some(10), ..done(Effect::Live) },
            },
        ),
        rep("set-profile", Reply::Done { to: envelope::id::SET_PROFILE, done: done(Effect::Live) }),
        rep("clear-game-slot", Reply::Done { to: envelope::id::CLEAR_GAME_SLOT, done: done(Effect::Live) }),
        rep("set-mode", Reply::Done { to: envelope::id::SET_MODE, done: done(Effect::NeedsRestart) }),
        rep("restart", Reply::Done { to: envelope::id::RESTART, done: done(Effect::Reenumerates) }),
        rep("factory-reset", Reply::Done { to: envelope::id::FACTORY_RESET, done: done(Effect::Reenumerates) }),
        // Errors.
        rep(
            "error-validation",
            Reply::Error({
                let e =
                    padii_config::GlobalRecord { fn_hold_ms: Some(1), ..Default::default() }.resolve(&S16).unwrap_err();
                padii_proto::Error::from_config(&e)
            }),
        ),
        rep(
            "error-newer-config",
            Reply::Error(padii_proto::Error {
                confirm_token: Some(0x7777_0001),
                ..padii_proto::Error::with_text(Code::NewerConfig)
            }),
        ),
        rep("error-bad-token", Reply::Error(padii_proto::Error::new(Code::BadToken))),
        rep(
            "game-slot-apply",
            Reply::Done {
                to: envelope::id::APPLY,
                done: Done {
                    game_hash: Some(factory_default(&S16).content_hash()),
                    config_gen: Some(46),
                    ..done(Effect::Live)
                },
            },
        ),
        // More unknown fields than `ignored` lists: the first 8, and
        // `ignored_more`.
        rep(
            "apply-ignored-more",
            Reply::Done {
                to: envelope::id::APPLY,
                done: Done {
                    ignored: Some({
                        let mut l = List::new();
                        for k in 0..8 {
                            l.push(text(&format!("profile[0].map[{k}]"))).unwrap();
                        }
                        l
                    }),
                    ignored_more: Some(true),
                    config_gen: Some(48),
                    ..done(Effect::Live)
                },
            },
        ),
        rep("error-reply-evicted", Reply::Error(padii_proto::Error::with_text(Code::ReplyEvicted))),
    ]);
    // The LED presets (M2 part H).
    v.extend([
        rep(
            "get-section-led-preset",
            Reply::GetSection(SectionData {
                section: SectionRef::LedPreset(3),
                offset: 0,
                total: preset.len() as u16,
                bytes: preset,
                crc: crc::crc32(preset),
                config_gen: 46,
            }),
        ),
        rep(
            "clear-led-preset",
            Reply::Done {
                to: envelope::id::CLEAR_LED_PRESET,
                done: Done { config_gen: Some(47), ..done(Effect::Live) },
            },
        ),
        rep(
            "list-led-presets",
            Reply::ListLedPresets(LedPresetList {
                entries: {
                    let mut l = List::new();
                    l.push(LedPresetEntry { slot: 3, name: text("Arcade"), hash: crc::crc32(preset) }).unwrap();
                    l.push(LedPresetEntry { slot: 9, name: text(""), hash: 0x2000_0009 }).unwrap();
                    l
                },
                next: None,
            }),
        ),
        // The pad's choice lists (2026-10-29): every kind, and a kind it
        // does not have.
        rep("choice-list", Reply::ListChoices(padii_proto::choices::list(ListChoices { kind: 0, first: 0 }))),
        rep("choice-list-colours", Reply::ListChoices(padii_proto::choices::list(ListChoices { kind: 1, first: 0 }))),
        rep(
            "choice-list-unknown-kind",
            Reply::ListChoices(padii_proto::choices::list(ListChoices { kind: 9, first: 0 })),
        ),
        rep(
            "error-preset-in-use",
            Reply::Error(padii_proto::Error {
                path: Some(text("profile[1].led_colours")),
                ..padii_proto::Error::with_text(Code::NoPreset)
            }),
        ),
        rep("error-not-supported", Reply::Error(padii_proto::Error::new(Code::NotSupported))),
        rep(
            "error-no-preset",
            Reply::Error({
                let p = Profile { led_colours: Some(LedColours::Custom(3)), ..factory_default(&S16) };
                let e = p.check_presets(SectionId::Profile(1), |_| false).unwrap_err();
                padii_proto::Error::from_config(&e)
            }),
        ),
    ]);
    // The firmware side of part C: the unsaved-changes refusal of a
    // host's SetProfile, and an input edge of a shift-layer system action.
    v.extend([
        rep(
            "error-unsaved-changes",
            Reply::Error(padii_proto::Error {
                confirm_token: Some(0x3070_0001),
                ..padii_proto::Error::with_text(Code::UnsavedChanges)
            }),
        ),
        rep(
            "events-system-action",
            Reply::Events(EventBatch {
                events: {
                    let mut l = List::new();
                    let edge = InputEdge {
                        key: keys::LEFT.0,
                        down: true,
                        action: Some(KeyAction::SocdCycle),
                        queued_us: None,
                    };
                    l.push(Event { seq: 400, time_us: 2_000_000, kind: Some(EventKind::Input(edge)) }).unwrap();
                    l.push(Event { seq: 401, time_us: 2_000_100, kind: Some(EventKind::ConfigChanged(50)) }).unwrap();
                    l
                },
                next: 402,
                more: false,
            }),
        ),
    ]);
    // The secrets (2026-11-04). Made-up bytes: 0, 1, 2, … 255, 0, 1, …,
    // never a real key.
    let secret: &'static [u8] = made_up_secret(SecretKind::Xsm3).leak();
    let live = Done { effect: Some(Effect::Live), ..Done::default() };
    v.extend([
        req("put-secret", Request::PutSecret(PutSecret { kind: Some(SecretKind::Xsm3), bytes: secret })),
        rep("put-secret", Reply::Done { to: envelope::id::PUT_SECRET, done: live.clone() }),
        req("erase-secret", Request::EraseSecret(EraseSecret { kind: Some(SecretKind::Xsm3) })),
        rep("erase-secret", Reply::Done { to: envelope::id::ERASE_SECRET, done: live }),
        req("secret-status", Request::SecretStatus(SecretStatus { kind: Some(SecretKind::Xsm3) })),
        rep(
            "secret-status",
            Reply::SecretStatus(SecretStatusReply {
                kind: Some(SecretKind::Xsm3),
                stored: true,
                crc: Some(crc::crc32(secret)),
                in_use: true,
                answered: 12,
                refused: 1,
                last_refusal: Some(3),
                longest_us: Some(6_200),
            }),
        ),
        rep(
            "secret-status-none",
            Reply::SecretStatus(SecretStatusReply {
                kind: Some(SecretKind::Xsm3),
                stored: false,
                crc: None,
                in_use: false,
                answered: 0,
                refused: 0,
                last_refusal: None,
                longest_us: None,
            }),
        ),
    ]);
    // The host port (2026-11-06): a wired Xbox 360 pad's identity and
    // interface classes (the S16's XInput capture, padii-identity's
    // `xinput-s16-gp2040.bin`); a failed attach; no device yet.
    let mut interfaces = List::new();
    for (number, subclass, protocol) in [(0, 0x5D, 0x01), (1, 0x5D, 0x03), (2, 0x5D, 0x02), (3, 0xFD, 0x13)] {
        interfaces.push(HostInterface { number, class: 0xFF, subclass, protocol }).unwrap();
    }
    v.extend([
        req("host-port", Request::HostPort(HostPort {})),
        rep(
            "host-port",
            Reply::HostPort(HostPortReply {
                attached: true,
                attaches: 3,
                detaches: 2,
                enumerated: 2,
                failures: 1,
                last_failure: Some(HostFailure::Timeout),
                speed: Some(HostSpeed::Full),
                vid: Some(0x045E),
                pid: Some(0x028E),
                class: Some(0xFF),
                subclass: Some(0xFF),
                protocol: Some(0xFF),
                bcd_usb: Some(0x0200),
                max_packet0: Some(64),
                config_len: Some(153),
                interfaces,
                longest_gap_us: Some(1_180),
                // Step 2 (2026-11-07): a retry, the polls of interface 0's
                // endpoint 0x81 (the capture's), and a 360 pad's input
                // report at rest: message 0x00, length 0x14 (20 bytes),
                // no button, the sticks and triggers at 0.
                retries: 1,
                report_interface: Some(0),
                report_endpoint: Some(0x81),
                reports: 1234,
                last_report: Some(HostReport::from_slice(&[
                    0x00, 0x14, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                ])),
                longest_wait_us: Some(15_060),
                late_places: List::from_slice(&[0x0F00_0123, 0x0400_0456, 0x0A00_0007, 0x0100_0002]),
                // The send (2026-11-07): interface 0's OUT endpoint 0x02
                // (the capture's `07 05 02 03 20 00 08`), the last report's
                // time, and a log: an attach, its enumeration, the first
                // report 9 ms later, and a rumble message sent (a 360
                // pad's `00 08 00 40 ff 00 00 00`, from the host).
                out_endpoint: Some(0x02),
                last_report_ms: Some(65_432),
                sends: 1,
                events: 7,
                log: List::from_slice(&[
                    HostEvent {
                        kind: Some(HostEventKind::Detach),
                        time_ms: 41_000,
                        vid: None,
                        pid: None,
                        result: None,
                        control: None,
                        value: None,
                    },
                    HostEvent { kind: Some(HostEventKind::Attach), time_ms: 52_100, ..HostEvent::default() },
                    HostEvent {
                        kind: Some(HostEventKind::Enumerated),
                        time_ms: 52_180,
                        vid: Some(0x045E),
                        pid: Some(0x028E),
                        result: None,
                        control: None,
                        value: None,
                    },
                    HostEvent { kind: Some(HostEventKind::FirstReport), time_ms: 52_189, ..HostEvent::default() },
                    HostEvent {
                        kind: Some(HostEventKind::Send),
                        time_ms: 60_002,
                        result: Some(HostSendResult::Sent),
                        ..HostEvent::default()
                    },
                ]),
                ..HostPortReply::default()
            }),
        ),
        rep(
            "host-port-failed",
            Reply::HostPort(HostPortReply {
                attached: true,
                attaches: 1,
                failures: 1,
                last_failure: Some(HostFailure::Stall),
                speed: Some(HostSpeed::Low),
                longest_gap_us: Some(1_020),
                ..HostPortReply::default()
            }),
        ),
        rep("host-port-none", Reply::HostPort(HostPortReply::default())),
        // The send (2026-11-07): a Switch Pro Controller's USB command
        // `80 02` (the handshake; the dekuNukem notes, and the PC's choice),
        // taken after 3 NAKs; a send with no device.
        req("host-send", Request::HostSend(HostSend { bytes: &[0x80, 0x02] })),
        // The control transfer (2026-11-07): GET_DESCRIPTOR of string 0
        // (USB 2.0 §9.4.3, §9.6.7), and the language ID table of a device
        // with US English only (0x0409); a SET_IDLE (HID 1.11 §7.2.4) with
        // no device.
        req(
            "host-control",
            Request::HostControl(HostControl {
                request_type: 0x80,
                request: 0x06,
                value: 0x0300,
                index: 0,
                length: 255,
                data: &[],
            }),
        ),
        rep(
            "host-control",
            Reply::HostControl(HostControlReply {
                result: Some(HostControlResult::Done),
                time_ms: 3_120,
                data: Some(HostControlData::from_slice(&[0x04, 0x03, 0x09, 0x04])),
            }),
        ),
        rep(
            "host-control-no-device",
            Reply::HostControl(HostControlReply {
                result: Some(HostControlResult::NoDevice),
                time_ms: 900,
                data: None,
            }),
        ),
        // The Switch host (2026-11-07): a read; the rumble bytes that
        // buzzed the 8BitDo Pro 3 on the S16 (docs/m6-rounds.md); the
        // automatic handshake off.
        req("host-switch", Request::HostSwitch(HostSwitch::default())),
        req(
            "host-switch-rumble",
            Request::HostSwitch(HostSwitch {
                rumble: Some([0x28, 0x88, 0x60, 0x61, 0x28, 0x88, 0x60, 0x61]),
                auto: None,
            }),
        ),
        req("host-switch-off", Request::HostSwitch(HostSwitch { rumble: None, auto: Some(false) })),
        // The Pro 3 receiver streaming on the S16: its status reply's MAC,
        // its device info (fw 03 48, type 3), a full report at rest from
        // the usbmon capture (sticks 7fa/80e and 7e6/833 with its
        // calibration f0 07 7f; accel -947 -4 3995, gyro -2 -19 -19), and
        // its IMU calibration.
        rep(
            "host-switch",
            Reply::HostSwitch(HostSwitchReply {
                state: Some(SwitchState::Streaming),
                attempts: 1,
                auto: true,
                mac: Some([0xE4, 0x17, 0xD8, 0xA5, 0x95, 0xD3]),
                firmware: Some([0x03, 0x48]),
                kind: Some(3),
                product: Some(HostReport::from_slice(b"Pro Controller")),
                reports: 13_513,
                rate: 83,
                last_ms: Some(219_000),
                buttons: Some(0),
                sticks: List::from_slice(&[161, 483, -161, 1080]),
                raw_sticks: List::from_slice(&[0x7FA, 0x80E, 0x7E6, 0x833]),
                accel: List::from_slice(&[-947, -4, 3995]),
                gyro: List::from_slice(&[-2, -19, -19]),
                battery: Some(0x60),
                timer: Some(0x30),
                stick_cal: true,
                imu_cal: Some([
                    0x99, 0x00, 0x49, 0x00, 0x27, 0x01, 0x00, 0x40, 0x00, 0x40, 0x00, 0x40, 0xF4, 0xFF, 0x00, 0x00,
                    0xFF, 0xFF, 0xE7, 0x3B, 0xE7, 0x3B, 0xE7, 0x3B,
                ]),
                rumble: Some([0x28, 0x88, 0x60, 0x61, 0x28, 0x88, 0x60, 0x61]),
                rumbles: 16,
                ..HostSwitchReply::new(true)
            }),
        ),
        // The Ultimate receiver: every step answered, no stream.
        rep(
            "host-switch-no-stream",
            Reply::HostSwitch(HostSwitchReply {
                state: Some(SwitchState::Stopped),
                stop: Some(SwitchStop::NoStream),
                step: Some(0x3000),
                attempts: 1,
                mac: Some([0xE4, 0x17, 0xD8, 0x80, 0x3D, 0xFB]),
                firmware: Some([0x03, 0x48]),
                kind: Some(3),
                ..HostSwitchReply::new(true)
            }),
        ),
        rep("host-switch-idle", Reply::HostSwitch(HostSwitchReply::new(true))),
        // The capture log (2026-11-11): the first part of a log, from the
        // header to the attach and the first bus reset (the log's format in
        // capture.rs); no log; the clear.
        req("get-capture", Request::GetCapture(GetCapture { offset: 0 })),
        req("get-capture-part", Request::GetCapture(GetCapture { offset: 448 })),
        rep(
            "get-capture",
            Reply::GetCapture(CaptureData {
                total: 1234,
                offset: 0,
                bytes: &[
                    0x55, 0x53, 0x42, 0x4C, 0x01, 0x02, 0x00, 0x00, 0xB2, 0x04, 0x00, 0x00, 0x2E, 0x00, 0x00, 0x00,
                    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0xC3, 0xC9, 0x01, 0x11, 0x22, 0x33, 0x44,
                    0x00, 0x01, 0x10, 0x27, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02, 0x40, 0x9C, 0x00, 0x00, 0x02,
                ],
                armed: false,
                recording: None,
            }),
        ),
        rep(
            "get-capture-none",
            Reply::GetCapture(CaptureData { total: 0, offset: 0, bytes: &[], armed: false, recording: None }),
        ),
        // The arm marker (2026-11-11): no log, armed for the next plug-in;
        // the arm.
        rep(
            "get-capture-armed",
            Reply::GetCapture(CaptureData { total: 0, offset: 0, bytes: &[], armed: true, recording: None }),
        ),
        // A capture of this boot that records (2026-11-11): no log on the
        // flash yet, 78 entries in RAM.
        rep(
            "get-capture-recording",
            Reply::GetCapture(CaptureData { total: 0, offset: 0, bytes: &[], armed: false, recording: Some(78) }),
        ),
        req("arm-capture", Request::ArmCapture(ArmCapture {})),
        rep(
            "arm-capture",
            Reply::Done { to: envelope::id::ARM_CAPTURE, done: Done { effect: Some(Effect::Live), ..Done::default() } },
        ),
        req("clear-capture", Request::ClearCapture(ClearCapture {})),
        rep(
            "clear-capture",
            Reply::Done {
                to: envelope::id::CLEAR_CAPTURE,
                done: Done { effect: Some(Effect::Live), ..Done::default() },
            },
        ),
        // The relay (2026-11-08): the Pro 3 receiver streaming, relayed to
        // the PC; the PC rumbles.
        rep(
            "host-switch-relay",
            Reply::HostSwitch(HostSwitchReply {
                state: Some(SwitchState::Streaming),
                attempts: 1,
                product: Some(HostReport::from_slice(b"Pro Controller")),
                reports: 2_490,
                rate: 83,
                last_ms: Some(31_004),
                relay: Some(padii_proto::HostRelay {
                    added: Some(padii_proto::padii_config::Added::Relay),
                    active: true,
                    fresh: true,
                    age_ms: Some(3),
                    relayed: 2_460,
                    neutral: 12,
                    rumbles: 4,
                    rumble: Some([0x28, 0x88, 0x60, 0x61, 0x28, 0x88, 0x60, 0x61]),
                }),
                ..HostSwitchReply::new(true)
            }),
        ),
        // The attach trace (2026-11-09): a warm attach of the Pro 3
        // receiver whose first read gets no answer, the read on the old
        // address, and the enumeration as 2dc8:310b later.
        rep(
            "host-switch-trace",
            Reply::HostSwitch(HostSwitchReply {
                trace: Some(padii_proto::HostTrace {
                    first_line: Some(padii_proto::HostLine::Full),
                    empty_samples: 0,
                    resumes: 1,
                    steps: List::from_slice(&[
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::Attach),
                            time_ms: 412,
                            value: Some(1),
                            ..Default::default()
                        },
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::FirstRead),
                            time_ms: 913,
                            value: Some(500),
                            failure: Some(HostFailure::Timeout),
                            addr: Some(0),
                            request: Some(6),
                            value_hi: Some(1),
                            stage: Some(padii_proto::HostStage::Setup),
                            answer: Some(padii_proto::HostAnswer::NoAnswer),
                            setups: Some(255),
                            ..Default::default()
                        },
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::OldAddress),
                            time_ms: 964,
                            failure: Some(HostFailure::Timeout),
                            addr: Some(1),
                            request: Some(6),
                            value_hi: Some(1),
                            stage: Some(padii_proto::HostStage::Setup),
                            answer: Some(padii_proto::HostAnswer::NoAnswer),
                            setups: Some(48),
                            ..Default::default()
                        },
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::Enumerated),
                            time_ms: 9_120,
                            value: Some(0x310B),
                            ..Default::default()
                        },
                    ]),
                    dropped: 0,
                }),
                ..HostSwitchReply::new(true)
            }),
        ),
        // The session end before a restart (2026-11-09): in the boot
        // before, the command 80 05 taken, its reply 81 05, the port reset
        // and the read of the receiver's descriptor (2dc8:310b); then the
        // warm attach of this boot and its enumeration.
        rep(
            "host-switch-end",
            Reply::HostSwitch(HostSwitchReply {
                trace: Some(padii_proto::HostTrace {
                    first_line: Some(padii_proto::HostLine::Full),
                    empty_samples: 0,
                    resumes: 1,
                    steps: List::from_slice(&[
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::EndCommand),
                            time_ms: 41_230,
                            value: Some(0x8005),
                            ..Default::default()
                        },
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::EndReply),
                            time_ms: 41_246,
                            value: Some(0x8105),
                            ..Default::default()
                        },
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::EndReset),
                            time_ms: 41_402,
                            value: Some(0x310B),
                            ..Default::default()
                        },
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::Attach),
                            time_ms: 498,
                            value: Some(1),
                            ..Default::default()
                        },
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::Enumerated),
                            time_ms: 631,
                            value: Some(0x310B),
                            ..Default::default()
                        },
                    ]),
                    dropped: 0,
                }),
                ..HostSwitchReply::new(true)
            }),
        ),
        // The carried session (2026-11-09): in the boot before, the carry
        // record of the Pro 3 receiver (057e:2009 on address 1); in this
        // boot the warm attach, the adopt with no reset, and the first
        // report with no toggle drop.
        rep(
            "host-switch-carry",
            Reply::HostSwitch(HostSwitchReply {
                trace: Some(padii_proto::HostTrace {
                    first_line: Some(padii_proto::HostLine::Full),
                    empty_samples: 0,
                    resumes: 1,
                    steps: List::from_slice(&[
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::CarrySaved),
                            time_ms: 52_310,
                            value: Some(0x2009),
                            addr: Some(1),
                            ..Default::default()
                        },
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::Attach),
                            time_ms: 402,
                            value: Some(1),
                            ..Default::default()
                        },
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::Adopted),
                            time_ms: 531,
                            value: Some(0x2009),
                            addr: Some(1),
                            ..Default::default()
                        },
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::FirstReport),
                            time_ms: 540,
                            value: Some(0),
                            ..Default::default()
                        },
                    ]),
                    dropped: 0,
                }),
                ..HostSwitchReply::new(true)
            }),
        ),
        // A carried session that was not used (2026-11-09): the check on
        // the old address got NAKs in its data stage until its limit, so
        // the reset and the enumeration followed.
        rep(
            "host-switch-carry-failed",
            Reply::HostSwitch(HostSwitchReply {
                trace: Some(padii_proto::HostTrace {
                    first_line: Some(padii_proto::HostLine::Full),
                    empty_samples: 0,
                    resumes: 1,
                    steps: List::from_slice(&[
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::CarrySaved),
                            time_ms: 52_310,
                            value: Some(0x2009),
                            addr: Some(1),
                            ..Default::default()
                        },
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::Attach),
                            time_ms: 402,
                            value: Some(1),
                            ..Default::default()
                        },
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::AdoptFailed),
                            time_ms: 733,
                            value: Some(padii_proto::HostAdoptFailure::Check.code()),
                            failure: Some(HostFailure::Timeout),
                            addr: Some(1),
                            request: Some(6),
                            value_hi: Some(1),
                            stage: Some(padii_proto::HostStage::Data),
                            answer: Some(padii_proto::HostAnswer::Nak),
                            bad_pid: None,
                            setups: Some(1),
                        },
                        padii_proto::HostStep {
                            kind: Some(padii_proto::HostStepKind::Enumerated),
                            time_ms: 9_020,
                            value: Some(0x310B),
                            ..Default::default()
                        },
                    ]),
                    dropped: 0,
                }),
                ..HostSwitchReply::new(true)
            }),
        ),
        // The USB Adapter 2's placeholder (2026-11-08).
        rep(
            "host-switch-placeholder",
            Reply::HostSwitch(HostSwitchReply {
                state: Some(SwitchState::Placeholder),
                attempts: 1,
                mac: Some([0x98, 0xB6, 0xE9, 0x12, 0x34, 0x56]),
                relay: Some(padii_proto::HostRelay {
                    added: Some(padii_proto::padii_config::Added::Off),
                    ..Default::default()
                }),
                ..HostSwitchReply::new(true)
            }),
        ),
        rep(
            "host-send",
            Reply::HostSend(HostSendReply {
                result: Some(HostSendResult::Sent),
                time_ms: 61_250,
                naks: 3,
                ..Default::default()
            }),
        ),
        rep(
            "host-send-no-device",
            Reply::HostSend(HostSendReply {
                result: Some(HostSendResult::NoDevice),
                time_ms: 1_200,
                naks: 0,
                ..Default::default()
            }),
        ),
    ]);
    v.push(Sample { name: "model-data-s16.cbor".into(), rule: Rule::ModelData, bytes: model.to_vec() });
    v.push(Sample { name: "led-preset-s16.cbor".into(), rule: Rule::LedPreset, bytes: preset.to_vec() });
    // The game screen (2026-11-06).
    let labels = labels_silksong_bytes();
    let labels: &'static [u8] = labels.leak();
    let screen = screen_bytes();
    let mut entries = List::new();
    for (slot, name, images) in
        [(0u8, "Default", None), (2, "Silksong", Some((crc::crc32(labels), crc::crc32(&screen))))]
    {
        let hash = factory_default(&S16).content_hash();
        let (labels_hash, screen_hash) = images.map_or((None, None), |(l, s)| (Some(l), Some(s)));
        let e = ProfileEntry {
            slot,
            name: text(name),
            enabled: true,
            hash,
            labels_hash,
            screen_hash,
            splash_hash: None,
            macros_hash: None,
        };
        entries.push(e).unwrap();
    }
    v.extend([
        req("put-labels", Request::Put(Put { section: SectionRef::Labels(2), offset: 0, bytes: labels })),
        req("put-game-splash", Request::Put(Put { section: SectionRef::GameSplash, offset: 448, bytes: &[0xAA; 448] })),
        req("get-section-game-labels", Request::GetSection(GetSection { section: SectionRef::GameLabels, offset: 0 })),
        req("get-section-screen", Request::GetSection(GetSection { section: SectionRef::Screen(15), offset: 0 })),
        rep("list-profiles-images", Reply::ListProfiles(ProfileList { entries, next: Some(3) })),
        rep(
            "status-game-screen",
            Reply::Status(StatusReply {
                mode: Some(InputMode::XInput),
                profile: 2,
                flags: status_flags::GAME_SLOT,
                uptime_ms: 3_600_000,
                config_gen: 50,
                profiles_gen: 12,
                last_result: 0,
                event_seq: 0,
                unsaved_profiles: Some(0),
                unsaved_presets: Some(0),
                next_mode: Some(InputMode::XInput),
                default_mode: Some(InputMode::XInput),
                presets_gen: Some(3),
                channel_gen: Some(50),
                game_labels_hash: Some(crc::crc32(labels)),
                game_screen_hash: None,
                game_splash_hash: Some(crc::crc32(&[0u8; 1024])),
                game_macros_hash: None,
                storage: None,
                variant: None,
                variant_hash: None,
                variants: None,
            }),
        ),
    ]);
    v.push(Sample { name: "labels-silksong.cbor".into(), rule: Rule::Labels, bytes: labels.to_vec() });
    v.push(Sample { name: "labels-sf6-positions.cbor".into(), rule: Rule::Labels, bytes: labels_sf6_bytes() });
    v.push(Sample { name: "screen-images.cbor".into(), rule: Rule::Screen, bytes: screen });
    // The macros (2026-11-10): the section by hand, and the messages that
    // carry it or its hash.
    let fireball: &'static [u8] = &MACROS_FIREBALL;
    let mut entries = List::new();
    let hash = factory_default(&S16).content_hash();
    for (slot, name, macros_hash) in [(0u8, "Default", None), (2, "SF6", Some(crc::crc32(fireball)))] {
        let e = ProfileEntry {
            slot,
            name: text(name),
            enabled: true,
            hash,
            labels_hash: None,
            screen_hash: None,
            splash_hash: None,
            macros_hash,
        };
        entries.push(e).unwrap();
    }
    v.extend([
        req("put-macros", Request::Put(Put { section: SectionRef::Macros(2), offset: 0, bytes: fireball })),
        req("get-section-game-macros", Request::GetSection(GetSection { section: SectionRef::GameMacros, offset: 0 })),
        rep("list-profiles-macros", Reply::ListProfiles(ProfileList { entries, next: None })),
        rep(
            "status-game-macros",
            Reply::Status(StatusReply {
                mode: Some(InputMode::XInput),
                profile: 2,
                flags: status_flags::GAME_SLOT,
                uptime_ms: 60_000,
                config_gen: 7,
                profiles_gen: 2,
                last_result: 0,
                event_seq: 0,
                unsaved_profiles: Some(0),
                unsaved_presets: Some(0),
                next_mode: Some(InputMode::XInput),
                default_mode: Some(InputMode::XInput),
                presets_gen: Some(0),
                channel_gen: Some(7),
                game_labels_hash: None,
                game_screen_hash: None,
                game_splash_hash: None,
                game_macros_hash: Some(crc::crc32(fireball)),
                storage: None,
                variant: None,
                variant_hash: None,
                variants: None,
            }),
        ),
        rep(
            "status-storage",
            Reply::Status(StatusReply {
                mode: Some(InputMode::XInput),
                profile: 0,
                flags: 0,
                uptime_ms: 60_000,
                config_gen: 3,
                profiles_gen: 1,
                last_result: 0,
                event_seq: 0,
                unsaved_profiles: Some(0),
                unsaved_presets: Some(0),
                next_mode: Some(InputMode::XInput),
                default_mode: Some(InputMode::XInput),
                presets_gen: Some(0),
                channel_gen: Some(3),
                game_labels_hash: None,
                game_screen_hash: None,
                game_splash_hash: None,
                game_macros_hash: None,
                // padii-store's worst case of the schema (the budget test).
                storage: Some(StorageUse { used: 31_904, capacity: 57_316, largest: 1024, image_slots: 3 }),
                variant: None,
                variant_hash: None,
                variants: None,
            }),
        ),
    ]);
    v.push(Sample { name: "macros-fireball.cbor".into(), rule: Rule::Macros, bytes: fireball.to_vec() });
    v.push(Sample { name: "variant-scorpion.cbor".into(), rule: Rule::Variant, bytes: variant_scorpion() });
    v.push(Sample { name: "variant-layout.cbor".into(), rule: Rule::Variant, bytes: variant_layout() });
    v.extend(variant_samples());
    // The relay's delays (2026-11-12): a read, a read with the reset, and
    // a reply of 1000 copies over 12 s (made-up counts: the layout only).
    v.extend([
        req("relay-delay", Request::RelayDelay(RelayDelay { reset: false })),
        req("relay-delay-reset", Request::RelayDelay(RelayDelay { reset: true })),
        rep(
            "relay-delay",
            Reply::RelayDelay(RelayDelayReply {
                to_endpoint: Delays {
                    count: 1000,
                    sum_us: 412_000,
                    max_us: 7_950,
                    buckets: [180, 420, 330, 40, 20, 10, 0, 0],
                },
                to_host: Delays {
                    count: 998,
                    sum_us: 4_990_000,
                    max_us: 9_100,
                    buckets: [0, 10, 60, 130, 260, 500, 38, 0],
                },
                since_ms: 12_040,
                replaced: None,
            }),
        ),
        rep("relay-delay-none", Reply::RelayDelay(RelayDelayReply::default())),
        // Latest wins (2026-11-12): 120 copies replaced on the IN endpoint.
        rep(
            "relay-delay-replaced",
            Reply::RelayDelay(RelayDelayReply {
                to_endpoint: Delays {
                    count: 1120,
                    sum_us: 2_240_000,
                    max_us: 7_900,
                    buckets: [300, 200, 220, 200, 120, 80, 0, 0],
                },
                to_host: Delays {
                    count: 1000,
                    sum_us: 4_100_000,
                    max_us: 8_400,
                    buckets: [0, 5, 60, 180, 300, 440, 15, 0],
                },
                since_ms: 8_000,
                replaced: Some(120),
            }),
        ),
    ]);
    v
}

/// The macros of a slot (padii-config's FIELDS.md, "A step"), by hand from
/// RFC 8949: macro 0 is Down, Down + Right, Right + West, 17 ms each.
#[rustfmt::skip]
pub const MACROS_FIREBALL: [u8; 20] = [
    0xA2,                   // map, 2 pairs
    0x00, 0x01,             // 0: schema 1
    0x01, 0x81,             // 1: array of 1
    0xA1, 0x00, 0x83,       // {0: array of 3 steps
    0x83, 0x00, 0x02, 0x11, //   [0, 0b0010 down, 17]
    0x83, 0x00, 0x0A, 0x11, //   [0, 0b1010 down + right, 17]
    0x83, 0x04, 0x08, 0x11, //   [0b100 west, 0b1000 right, 17]
];

/// Whole frames: the header and a message.
pub fn frames() -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut buf = [0u8; 1024];
    let n =
        Request::Begin(Begin { expect_config_gen: 41 }).to_frame(Header::request(0xA1B2_C3D4, 7), &mut buf).unwrap();
    out.push(("frame-begin.req.bin".into(), buf[..n].to_vec()));
    let n = Reply::Status(StatusReply {
        mode: Some(InputMode::XInput),
        profile: 0,
        flags: 0,
        uptime_ms: 1000,
        config_gen: 1,
        profiles_gen: 1,
        last_result: 0,
        event_seq: 0,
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
    })
    .to_frame(Header::reply(0, 0), &mut buf)
    .unwrap();
    out.push(("frame-status-direct.rep.bin".into(), buf[..n].to_vec()));
    out.push(("frame-pending.rep.bin".into(), Header::pending(0xA1B2_C3D4, 7).to_bytes().to_vec()));
    let mut events = List::new();
    events.push(Event { seq: 9, time_us: 5000, kind: Some(EventKind::SystemLayer(false)) }).unwrap();
    let n = Reply::Events(EventBatch { events, next: 10, more: false }).to_frame(Header::event(), &mut buf).unwrap();
    out.push(("frame-event-push.bin".into(), buf[..n].to_vec()));
    out
}
