//! The largest of each message fits one frame (512 bytes with the
//! header), so the firmware's fixed buffers always hold it. `cargo test
//! -p padii-proto --test sizes -- --nocapture` prints the sizes.

use padii_config::{Button, InputMode, KeyAction, WireText};
use padii_proto::error::{PATH_LEN, TEXT_LEN};
use padii_proto::frame::MAX_MESSAGE_LEN;
use padii_proto::model::{MAX_MODEL_DATA_LEN, MAX_MODEL_KEYS};
use padii_proto::*;

fn text<const N: usize>() -> WireText<N> {
    WireText::Ok(core::iter::repeat_n('x', N).collect())
}

fn s(n: usize) -> &'static str {
    "x".repeat(n).leak()
}

fn len_req(r: Request) -> usize {
    let mut buf = [0u8; 4096];
    r.encode(&mut buf).unwrap()
}

fn len_rep(r: Reply) -> usize {
    let mut buf = [0u8; 4096];
    r.encode(&mut buf).unwrap()
}

fn list<T: Clone, const N: usize>(x: T) -> List<T, N> {
    List::from_slice(&vec![x; N])
}

fn max_entry() -> ProfileEntry {
    ProfileEntry {
        slot: 15,
        name: text(),
        enabled: false,
        hash: u32::MAX,
        labels_hash: Some(u32::MAX),
        screen_hash: Some(u32::MAX),
        splash_hash: Some(u32::MAX),
        macros_hash: Some(u32::MAX),
    }
}

/// The longest list entries fit `MAX_ENTRY_LEN` (the firmware keeps each
/// one encoded in that room).
#[test]
fn the_longest_list_entries_fit_max_entry_len() {
    let mut buf = [0u8; 256];
    let mut n = |v: &dyn Fn(&mut minicbor::encode::write::Cursor<&mut [u8]>)| {
        let mut c = minicbor::encode::write::Cursor::new(&mut buf[..]);
        v(&mut c);
        c.position()
    };
    let profile = n(&|c| minicbor::encode(max_entry(), c).unwrap());
    let preset = n(&|c| minicbor::encode(LedPresetEntry { slot: 15, name: text(), hash: u32::MAX }, c).unwrap());
    // 47 with the image hashes (2026-11-06), 53 with the macros hash
    // (2026-11-10), 134 with a profile name of 96 bytes (2026-11-11).
    assert_eq!(profile, 134);
    assert!(preset <= MAX_ENTRY_LEN && profile <= MAX_ENTRY_LEN, "{profile} {preset}");
}

fn max_event(seq: u16) -> Event {
    Event {
        seq: u16::MAX - seq,
        time_us: u32::MAX,
        kind: Some(EventKind::Input(InputEdge {
            key: 255,
            down: true,
            action: Some(KeyAction::Button(Button::Misc1)),
            queued_us: Some(u16::MAX),
        })),
    }
}

/// The largest event of the host port's log: a detach with the device's ID.
/// Each kind has its own fields only: a send its result, a control its
/// result and `wValue`.
fn largest_host_event() -> HostEvent {
    let detach = HostEvent {
        kind: Some(HostEventKind::Detach),
        time_ms: u32::MAX,
        vid: Some(u16::MAX),
        pid: Some(u16::MAX),
        ..HostEvent::default()
    };
    let send = HostEvent {
        kind: Some(HostEventKind::Send),
        time_ms: u32::MAX,
        result: Some(HostSendResult::BadHandshake),
        ..HostEvent::default()
    };
    let control = HostEvent {
        kind: Some(HostEventKind::Control),
        time_ms: u32::MAX,
        control: Some(HostControlResult::Failed),
        value: Some(u16::MAX),
        ..HostEvent::default()
    };
    let len = |e: &HostEvent| {
        let mut buf = [0u8; 64];
        let mut cur = minicbor::encode::write::Cursor::new(&mut buf[..]);
        minicbor::encode(e, &mut cur).unwrap();
        cur.position()
    };
    assert!(len(&send) <= len(&detach) && len(&control) <= len(&detach));
    detach
}

#[test]
fn the_largest_messages_fit_a_frame() {
    let bytes = [0xFFu8; CHUNK_LEN];
    let caps = (0..MAX_CAPS as u16).map(|n| n * 4).fold(CapSet::new(), padii_proto::CapSet::with);
    let sizes = [
        (
            "Hello reply",
            len_rep(Reply::Hello(HelloReply {
                magic: HELLO_MAGIC,
                major: u16::MAX,
                minor: u16::MAX,
                nonce: u16::MAX,
                token: u32::MAX,
                capabilities: caps,
                build_id: s(BUILD_ID_LEN),
                board_uid: [0xFF; 8],
                board: s(BOARD_ID_LEN),
                board_name: s(BOARD_NAME_LEN),
                model_id: s(padii_config::ID_LEN),
                model_hash: u32::MAX,
                key_count: u8::MAX,
                modes: list(InputMode::Learn),
                slot_count: u8::MAX,
                name_len: u8::MAX,
                staging_len: u16::MAX,
                led_preset_count: u8::MAX,
                unsaved_sections: Some(u8::MAX),
                staged_sections: Some(u8::MAX),
                name: Some(s(padii_config::EFFECTIVE_NAME_LEN)),
                profile_name: Some(NameLimit { chars: u8::MAX, bytes: u8::MAX }),
                variant_name: Some(NameLimit { chars: u8::MAX, bytes: u8::MAX }),
                macro_name_len: Some(u8::MAX),
                variant_short_len: Some(u8::MAX),
            })),
        ),
        (
            "ChoiceList",
            len_rep(Reply::ListChoices(ChoiceList {
                kind: u8::MAX,
                total: u8::MAX,
                entries: list(ChoiceEntry {
                    code: u8::MAX,
                    name: text(),
                    params: Some(u8::MAX),
                    rgb: Some(padii_config::Rgb(u32::MAX)),
                    colour: Some(u8::MAX),
                    key: text(),
                }),
                next: Some(u8::MAX),
            })),
        ),
        (
            "LedPresetList",
            len_rep(Reply::ListLedPresets(LedPresetList {
                entries: list(LedPresetEntry { slot: 15, name: text(), hash: u32::MAX }),
                next: Some(u8::MAX),
            })),
        ),
        (
            "Status reply",
            len_rep(Reply::Status(StatusReply {
                mode: Some(InputMode::Learn),
                profile: u8::MAX,
                flags: u32::MAX,
                uptime_ms: u64::MAX,
                config_gen: u32::MAX,
                profiles_gen: u32::MAX,
                last_result: u16::MAX,
                event_seq: u16::MAX,
                unsaved_profiles: Some(u16::MAX),
                unsaved_presets: Some(u16::MAX),
                next_mode: Some(InputMode::Learn),
                default_mode: Some(InputMode::Learn),
                presets_gen: Some(u32::MAX),
                channel_gen: Some(u32::MAX),
                game_labels_hash: Some(u32::MAX),
                game_screen_hash: Some(u32::MAX),
                game_splash_hash: Some(u32::MAX),
                game_macros_hash: Some(u32::MAX),
                storage: Some(StorageUse {
                    used: u32::MAX,
                    capacity: u32::MAX,
                    largest: u16::MAX,
                    image_slots: u8::MAX,
                }),
                variant: Some(u8::MAX),
                variant_hash: Some(u32::MAX),
                variants: Some(VariantUse { used: u32::MAX, capacity: u32::MAX, largest: u16::MAX, count: u16::MAX }),
            })),
        ),
        (
            // Names of 16 bytes (the limit before 2026-11-11): all 16 with
            // no hash.
            "ProfileList, names of 16 bytes, no images",
            len_rep(Reply::ListProfiles(ProfileList {
                entries: list(ProfileEntry {
                    name: WireText::new("0123456789abcdef").unwrap(),
                    labels_hash: None,
                    screen_hash: None,
                    splash_hash: None,
                    macros_hash: None,
                    ..max_entry()
                }),
                next: Some(u8::MAX),
            })),
        ),
        (
            // With the image hashes (2026-11-06), the macros hash
            // (2026-11-10) and names of 96 bytes (2026-11-11) the pad sends
            // the entries that fit, and `next`.
            "ProfileList, 3 entries with every hash",
            len_rep(Reply::ListProfiles(ProfileList {
                entries: List::from_slice(&vec![max_entry(); 3]),
                next: Some(u8::MAX),
            })),
        ),
        (
            "EventBatch",
            len_rep(Reply::Events(EventBatch {
                events: List::from_slice(&(0..MAX_EVENTS as u16).map(max_event).collect::<Vec<_>>()),
                next: u16::MAX,
                more: true,
            })),
        ),
        (
            "InputState reply",
            len_rep(Reply::InputState(InputStateReply {
                keys: u64::MAX,
                buttons: u64::MAX,
                dpad: u8::MAX,
                event_seq: u16::MAX,
            })),
        ),
        (
            "SectionData",
            len_rep(Reply::GetSection(SectionData {
                section: SectionRef::ProfileMeta(255),
                offset: u16::MAX,
                total: u16::MAX,
                bytes: &bytes,
                crc: u32::MAX,
                config_gen: u32::MAX,
            })),
        ),
        (
            "CaptureData",
            len_rep(Reply::GetCapture(CaptureData {
                total: u32::MAX,
                offset: u32::MAX,
                bytes: &bytes,
                armed: true,
                recording: Some(u32::MAX),
            })),
        ),
        ("GetCapture", len_req(Request::GetCapture(GetCapture { offset: u32::MAX }))),
        (
            // 32 entries at their longest (2026-11-11).
            "VariantList",
            len_rep(Reply::ListVariants(VariantList {
                entries: {
                    let mut l = List::new();
                    while l.push(VariantEntry { id: u8::MAX, len: u16::MAX, hash: u32::MAX }).is_ok() {}
                    l
                },
                next: Some(u8::MAX),
                storage: Some(VariantUse { used: u32::MAX, capacity: u32::MAX, largest: u16::MAX, count: u16::MAX }),
            })),
        ),
        ("ListVariants", len_req(Request::ListVariants(ListVariants { first: u8::MAX }))),
        ("SelectVariant", len_req(Request::SelectVariant(SelectVariant { id: Some(u8::MAX) }))),
        (
            "Done",
            len_rep(Reply::Done {
                to: envelope::id::FACTORY_RESET,
                done: Done {
                    effect: Some(Effect::Reenumerates),
                    ignored: Some(list(text::<PATH_LEN>())),
                    config_gen: Some(u32::MAX),
                    profiles_gen: Some(u32::MAX),
                    hashes: Some(list(SlotHash { slot: 255, hash: u32::MAX })),
                    game_hash: Some(u32::MAX),
                    staged: Some(u16::MAX),
                    ignored_more: Some(true),
                },
            }),
        ),
        (
            "Error",
            len_rep(Reply::Error(padii_proto::Error {
                code: u16::MAX,
                text: Some(text::<TEXT_LEN>()),
                path: Some(text()),
                confirm_token: Some(u32::MAX),
            })),
        ),
        ("Put", len_req(Request::Put(Put { section: SectionRef::ProfileMeta(255), offset: u16::MAX, bytes: &bytes }))),
        (
            "PutSecret",
            len_req(Request::PutSecret(PutSecret {
                kind: Some(SecretKind::Xsm3),
                bytes: &[0xFF; padii_proto::secret::XSM3_LEN],
            })),
        ),
        (
            "SecretStatus reply",
            len_rep(Reply::SecretStatus(SecretStatusReply {
                kind: Some(SecretKind::Xsm3),
                stored: true,
                crc: Some(u32::MAX),
                in_use: true,
                answered: u32::MAX,
                refused: u32::MAX,
                last_refusal: Some(u8::MAX),
                longest_us: Some(u32::MAX),
            })),
        ),
        (
            "HostPort reply",
            len_rep(Reply::HostPort(HostPortReply {
                attached: true,
                attaches: u32::MAX,
                detaches: u32::MAX,
                enumerated: u32::MAX,
                failures: u32::MAX,
                last_failure: Some(HostFailure::Other),
                speed: Some(HostSpeed::Full),
                vid: Some(u16::MAX),
                pid: Some(u16::MAX),
                class: Some(u8::MAX),
                subclass: Some(u8::MAX),
                protocol: Some(u8::MAX),
                bcd_usb: Some(u16::MAX),
                max_packet0: Some(u8::MAX),
                config_len: Some(u16::MAX),
                interfaces: List::from_slice(
                    &[HostInterface { number: u8::MAX, class: u8::MAX, subclass: u8::MAX, protocol: u8::MAX }; 8],
                ),
                longest_gap_us: Some(u32::MAX),
                retries: u32::MAX,
                report_interface: Some(u8::MAX),
                report_endpoint: Some(u8::MAX),
                reports: u32::MAX,
                last_report: Some(HostReport::from_slice(&[u8::MAX; 64])),
                longest_wait_us: Some(u32::MAX),
                late_places: List::from_slice(&[u32::MAX; 4]),
                out_endpoint: Some(u8::MAX),
                last_report_ms: Some(u32::MAX),
                sends: u32::MAX,
                events: u32::MAX,
                // An event has the fields of its kind only (2026-11-07):
                // the largest is a detach with the ID, larger than a
                // send (its result) or a control (its result and wValue).
                log: List::from_slice(&[largest_host_event(); padii_proto::host::MAX_HOST_EVENTS]),
                in_bad_crc: u32::MAX,
                in_toggle_drops: u32::MAX,
                in_bad_packets: u32::MAX,
            })),
        ),
        ("HostSend", len_req(Request::HostSend(HostSend { bytes: &[u8::MAX; 64] }))),
        (
            "HostSend reply",
            len_rep(Reply::HostSend(HostSendReply {
                result: Some(HostSendResult::Failed),
                time_ms: u32::MAX,
                naks: u16::MAX,
                no_answers: u16::MAX,
                bad_handshakes: u16::MAX,
                bad_pid: Some(u8::MAX),
            })),
        ),
        (
            "HostControl",
            len_req(Request::HostControl(HostControl {
                request_type: u8::MAX,
                request: u8::MAX,
                value: u16::MAX,
                index: u16::MAX,
                length: u16::MAX,
                data: &[u8::MAX; padii_proto::host::MAX_HOST_CONTROL_OUT],
            })),
        ),
        (
            "HostControl reply",
            len_rep(Reply::HostControl(HostControlReply {
                result: Some(HostControlResult::Failed),
                time_ms: u32::MAX,
                data: Some(HostControlData::from_slice(&[u8::MAX; padii_proto::host::MAX_HOST_CONTROL_IN])),
            })),
        ),
        ("HostSwitch", len_req(Request::HostSwitch(HostSwitch { rumble: Some([u8::MAX; 8]), auto: Some(false) }))),
        (
            "HostSwitch reply",
            len_rep(Reply::HostSwitch(HostSwitchReply {
                state: Some(SwitchState::Stopped),
                stop: Some(SwitchStop::NoReply),
                step: Some(u16::MAX),
                attempts: u8::MAX,
                auto: true,
                mac: Some([u8::MAX; 6]),
                firmware: Some([u8::MAX; 2]),
                kind: Some(u8::MAX),
                product: Some(HostReport::from_slice(&[u8::MAX; 64])),
                reports: u32::MAX,
                rate: u16::MAX,
                gaps: u32::MAX,
                bad: u32::MAX,
                last_ms: Some(u32::MAX),
                buttons: Some(u32::MAX),
                sticks: List::from_slice(&[i16::MIN; 4]),
                raw_sticks: List::from_slice(&[u16::MAX; 4]),
                accel: List::from_slice(&[i16::MIN; 3]),
                gyro: List::from_slice(&[i16::MIN; 3]),
                battery: Some(u8::MAX),
                timer: Some(u8::MAX),
                stick_cal: true,
                imu_cal: Some([u8::MAX; 24]),
                rumble: Some([u8::MAX; 8]),
                rumbles: u32::MAX,
                resends: u32::MAX,
                send_failures: u32::MAX,
                relay: Some(padii_proto::HostRelay {
                    added: Some(padii_proto::padii_config::Added::Relay),
                    active: true,
                    fresh: true,
                    age_ms: Some(u32::MAX),
                    relayed: u32::MAX,
                    neutral: u32::MAX,
                    rumbles: u32::MAX,
                    rumble: Some([u8::MAX; 8]),
                }),
                trace: Some(largest_host_trace()),
            })),
        ),
        ("RelayDelay", len_req(Request::RelayDelay(RelayDelay { reset: true }))),
        (
            "RelayDelay reply",
            len_rep(Reply::RelayDelay(RelayDelayReply {
                to_endpoint: Delays {
                    count: u32::MAX,
                    sum_us: u64::MAX,
                    max_us: u32::MAX,
                    buckets: [u32::MAX; DELAY_BUCKETS],
                },
                to_host: Delays {
                    count: u32::MAX,
                    sum_us: u64::MAX,
                    max_us: u32::MAX,
                    buckets: [u32::MAX; DELAY_BUCKETS],
                },
                since_ms: u32::MAX,
                replaced: Some(u32::MAX),
            })),
        ),
        (
            "SetProfileMeta",
            len_req(Request::SetProfileMeta(SetProfileMeta { slot: 255, name: Some(text()), enabled: Some(true) })),
        ),
    ];
    for (name, n) in sizes {
        println!("{name}: at most {n} bytes (limit {MAX_MESSAGE_LEN})");
        assert!(n <= MAX_MESSAGE_LEN, "{name}: {n} > {MAX_MESSAGE_LEN}");
    }
}

#[test]
fn every_model_fits_the_model_data_limit() {
    for board in padii_boards::BOARDS {
        assert!(board.id.len() <= BOARD_ID_LEN && board.name.len() <= BOARD_NAME_LEN, "{}", board.id);
        for model in board.models {
            assert!(model.keys.len() <= MAX_MODEL_KEYS, "{}", model.id);
            let mut buf = [0u8; MAX_MODEL_DATA_LEN];
            let mut cur = minicbor::encode::write::Cursor::new(&mut buf[..]);
            minicbor::encode(ModelView::new(board, model), &mut cur).unwrap();
            let n = cur.position();
            println!("model data {}: {n} bytes, {} parts", model.id, n.div_ceil(CHUNK_LEN));
        }
    }
}

/// The largest attach trace (2026-11-09): every step with every field at
/// its largest value.
fn largest_host_trace() -> padii_proto::HostTrace {
    use padii_proto::{HostAnswer, HostFailure, HostLine, HostStage, HostStep, HostStepKind, HostTrace};
    let step = HostStep {
        kind: Some(HostStepKind::OldAddress),
        time_ms: u32::MAX,
        value: Some(u16::MAX),
        failure: Some(HostFailure::Other),
        addr: Some(u8::MAX),
        request: Some(u8::MAX),
        value_hi: Some(u8::MAX),
        stage: Some(HostStage::Status),
        answer: Some(HostAnswer::Overflow),
        bad_pid: Some(u8::MAX),
        setups: Some(u8::MAX),
    };
    HostTrace {
        first_line: Some(HostLine::Low),
        empty_samples: u16::MAX,
        resumes: u16::MAX,
        steps: List::from_slice(&[step; padii_proto::host_trace::MAX_TRACE_STEPS]),
        dropped: u16::MAX,
    }
}
