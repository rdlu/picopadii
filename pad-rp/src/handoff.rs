//! The restart hand-off: what a restart in another input mode keeps
//! (configuration §7.4, "As built", M2 part E).
//!
//! A change of input mode is a new USB device. embassy-usb builds the
//! device once, for one identity, from `'static` buffers, and the
//! endpoints belong to tasks that never end; so the firmware changes the
//! mode by a **watchdog reset** that goes through the same boot as a
//! plug-in, and hands the new mode to the next boot in RAM that the reset
//! keeps (`restart.rs`, next to the crash record). The hand-off also keeps
//! what the reset would lose: the active profile slot, and each section
//! of the RAM config that differs from the flash, as the CBOR a save
//! would write. So nothing unsaved is lost, and the unsaved icon stays.
//!
//! **The game slot** (decision 2026-10-29, "The game slot for a game
//! launcher"): the record also carries the game slot when it is set, as
//! the CBOR of its full `ProfileRecord`. A set game slot is always the
//! running profile (`Service::profile`): no state "set but not active"
//! exists, so the length is all the next boot needs. That boot sets it
//! again, and the input loop runs it from the first pass. The config
//! service checks its LED presets again once the slot index is built
//! (`Service::check_game_presets`).
//!
//! **The size rule.** Each part has its own room at its maximum length
//! (global 512 B, meta 112 B, profile 1024 B, game slot 1024 B), so all
//! of them always fit together: no part ever pushes out another one. The
//! `.handoff` region is 3072 B (`memory-rp2040.x`, `memory-rp235x.x`;
//! 2816 B before the profile name of 96 bytes, 2026-11-11;
//! 1792 B before the profile's field 17, 2026-10-29); [`LEN`] is 2694 B
//! (2692 B before the variant pick, 2612 B before the profile name of 96
//! bytes, 2026-11-11),
//! and a check below stops the build if it grows over [`REGION_LEN`].
//!
//! **No restart loop.** The boot after a restart takes the mode of the
//! record, never a boot key, a profile's `mode` or the game slot's
//! `mode`. A game slot's `mode` makes no pending mode and no restart
//! (`config::pending_mode` and `Service::next_mode` read the active
//! profile only), so nothing restarts the pad on its own after the boot.
//!
//! **The variant pick** (2026-11-11, configuration §7.1.2): the record
//! keeps the active variant's pick (`SelectVariant`, the variant layer),
//! so a restart in another mode keeps the character. A plug-in starts
//! with the profile's default variant.
//!
//! A power cut clears the RAM (the record then fails its CRC): the mode
//! and the game slot last until the next plug-in, as §7.4 asks. A mode picked in the
//! system layer also becomes the global default mode in RAM, so the save
//! key makes it the default.
//!
//! Layout, little-endian:
//!
//! | Bytes | Field |
//! |---|---|
//! | 0–3 | magic `"PCHO"` |
//! | 4 | version (3; version 2 had no variant pick, version 1 no game slot: both are refused) |
//! | 5 | the mode (`Mode as u8`) |
//! | 6 | the active slot |
//! | 7 | flags: bit 0, the mode was picked (it becomes the default); bits 4–7, the mode to go back to when the relay goes off, `Mode as u8` + 1 (0: none; 2026-11-08) |
//! | 8–13 | the lengths of the carried global, meta and profile sections (0: not carried) |
//! | 14–15 | the length of the game slot (0: not set) |
//! | 16–19 | CRC-32 of bytes 0–15 and of bytes 20 to the data's end |
//! | 20 | the variant pick: 0 the profile's default, 1 no variant, 2 the variant in byte 21 |
//! | 21 | the picked variant's ID |
//! | 22– | the sections, one after the other, then the game slot |
//!
//! Pure: no hardware types. The host tests include this file.

use crate::config::{self, Config, Part};
use crate::mode::Mode;
use padii_boards::Model;
use padii_config::crc::Crc32;
use padii_config::{
    MAX_GLOBAL_LEN, MAX_META_LEN, MAX_PROFILE_LEN, Profile, ProfileRecord, Slot, decode_section, encode_section,
};

pub const MAGIC: u32 = u32::from_le_bytes(*b"PCHO");
/// 2 since the game slot (2026-10-29); 3 since the variant pick
/// (2026-11-11).
pub const VERSION: u8 = 3;
const HEADER: usize = 22;
/// Where the variant pick is.
const PICK_AT: usize = 20;
/// The game slot's room: a full `ProfileRecord`.
pub const GAME_LEN: usize = MAX_PROFILE_LEN;
/// The largest of each section and the largest game slot, one after the
/// other.
pub const DATA_LEN: usize = MAX_GLOBAL_LEN + MAX_META_LEN + MAX_PROFILE_LEN + GAME_LEN;
/// The whole record.
pub const LEN: usize = HEADER + DATA_LEN;
/// The `.handoff` region of the linker scripts (`memory-rp2040.x`,
/// `memory-rp235x.x`): change them together.
pub const REGION_LEN: usize = 3072;
const _: () = assert!(LEN <= REGION_LEN, "the hand-off record does not fit its region");
/// Where the game slot's length is.
const GAME_AT: usize = 14;

const PICKED: u8 = 1;
/// Bits 4–7 of the flags: the relay's mode to go back to, + 1.
const BACK_SHIFT: u8 = 4;
const _: () = assert!(Mode::ALL.len() < 15);

/// What the next boot does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Handoff {
    /// The input mode of the next boot.
    pub mode: Mode,
    /// The active profile slot.
    pub slot: u8,
    /// The mode was picked in the system layer: it becomes the global
    /// default mode in RAM (saved by the save key). False for "apply
    /// now", the active profile's pending mode.
    pub picked: bool,
    /// A relay boot (2026-11-08, `relay.rs`): the mode to go back to when
    /// the relay goes off. `None`: not a relay boot.
    pub back: Option<Mode>,
    /// The variant pick of the running profile (2026-11-11): `None` for
    /// the profile's default, `Some(None)` for no variant.
    pub variant_pick: Option<Option<u8>>,
}

/// A record that checks: the hand-off and the carried sections' bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Read<'a> {
    pub handoff: Handoff,
    /// By [`Part`]: the bytes of a section that differed from the flash.
    pub parts: [Option<&'a [u8]>; 3],
    /// The game slot's bytes, when it was set.
    pub game: Option<&'a [u8]>,
}

/// Writes the record for a restart into `out`: the hand-off, every
/// section of `cfg` that differs from the flash, and the game slot
/// `game` when it is set. Only a part that does not encode (a bug) is
/// left out.
pub fn write(cfg: &Config, game: Option<&Profile>, h: Handoff, out: &mut [u8; LEN]) {
    out.fill(0);
    out[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    out[4] = VERSION;
    out[5] = h.mode as u8;
    out[6] = h.slot;
    // A mode code is below 15 (`Mode::ALL` has 9): + 1 fits 4 bits.
    let back = h.back.map_or(0, |m| (m as u8 + 1) << BACK_SHIFT);
    out[7] = if h.picked { PICKED } else { 0 } | back;
    out[PICK_AT..PICK_AT + 2].copy_from_slice(&match h.variant_pick {
        None => [0, 0],
        Some(None) => [1, 0],
        Some(Some(id)) => [2, id],
    });
    let mut at = HEADER;
    for part in cfg.unsaved_parts() {
        let max = max_len(part);
        let dst = &mut out[at..at + max];
        let n = match part {
            Part::Global => encode_section(&cfg.global.to_record(), dst),
            Part::Meta => encode_section(&cfg.meta.to_record(), dst),
            Part::Profile => encode_section(&cfg.profile.to_record(), dst),
        };
        if let Ok(n) = n {
            out[8 + 2 * part as usize..10 + 2 * part as usize].copy_from_slice(&(n as u16).to_le_bytes());
            at += n;
        }
    }
    if let Some(g) = game
        && let Ok(n) = encode_section(&g.to_record(), &mut out[at..at + GAME_LEN])
    {
        // At most GAME_LEN (600): fits a u16.
        out[GAME_AT..GAME_AT + 2].copy_from_slice(&(n as u16).to_le_bytes());
        at += n;
    }
    let crc = crc(out, at);
    out[16..20].copy_from_slice(&crc.to_le_bytes());
}

fn max_len(part: Part) -> usize {
    match part {
        Part::Global => MAX_GLOBAL_LEN,
        Part::Meta => MAX_META_LEN,
        Part::Profile => MAX_PROFILE_LEN,
    }
}

fn crc(rec: &[u8; LEN], end: usize) -> u32 {
    let mut c = Crc32::new();
    c.update(&rec[0..16]);
    c.update(&rec[PICK_AT..end]);
    c.finish()
}

/// The record, if `rec` holds a valid one (magic, version, mode, lengths
/// and CRC): after a power-up the RAM holds any bytes.
pub fn read(rec: &[u8; LEN]) -> Option<Read<'_>> {
    if u32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]) != MAGIC || rec[4] != VERSION {
        return None;
    }
    let mode = Mode::from_code(rec[5])?;
    let mut lens = [0usize; 3];
    for (i, l) in lens.iter_mut().enumerate() {
        *l = u16::from_le_bytes([rec[8 + 2 * i], rec[9 + 2 * i]]) as usize;
    }
    let game = u16::from_le_bytes([rec[GAME_AT], rec[GAME_AT + 1]]) as usize;
    if lens.iter().zip(config::Part::ALL).any(|(l, p)| *l > max_len(p)) || game > GAME_LEN {
        return None;
    }
    let end = HEADER + lens.iter().sum::<usize>() + game;
    if u32::from_le_bytes([rec[16], rec[17], rec[18], rec[19]]) != crc(rec, end) {
        return None;
    }
    let mut parts = [None; 3];
    let mut at = HEADER;
    for (i, l) in lens.into_iter().enumerate() {
        if l > 0 {
            parts[i] = Some(&rec[at..at + l]);
        }
        at += l;
    }
    let game = (game > 0).then(|| &rec[at..at + game]);
    let back = match rec[7] >> BACK_SHIFT {
        0 => None,
        c => Some(Mode::from_code(c - 1)?),
    };
    let variant_pick = match rec[PICK_AT] {
        0 => None,
        1 => Some(None),
        2 => Some(Some(rec[PICK_AT + 1])),
        _ => return None,
    };
    let handoff = Handoff { mode, slot: rec[6], picked: rec[7] & PICKED != 0, back, variant_pick };
    Some(Read { handoff, parts, game })
}

/// The carried game slot, decoded and resolved as `Apply` does it.
/// `None` when none was set, or when it does not resolve (it was valid
/// when written, so a bug): the pad then runs the active profile. The
/// LED presets are checked later, against the slot index
/// (`Service::check_game_presets`).
pub fn game(r: &Read<'_>, model: &Model) -> Option<Profile> {
    let rec = decode_section::<ProfileRecord>(r.game?).ok()?;
    rec.resolve(Slot::Game, model).ok()
}

/// Lays the carried sections over a config loaded from the flash for
/// `r.handoff.slot` (they show as unsaved again), and a picked mode over
/// the default mode. A carried section that does not resolve (it was
/// valid when written, so a bug) is left out.
pub fn restore(cfg: &mut Config, r: &Read<'_>, model: &Model) {
    // The globals in one edit. A part is unsaved only where it differs
    // from the flash (round 11, `Config`'s baseline): a carried default
    // mode that the picked mode undoes is no change (round 10: HID, then
    // back to XInput, showed the unsaved icon).
    let mut global = cfg.global.clone();
    if let Some(b) = r.parts[Part::Global as usize] {
        let g = config::global_from(Ok(Some(b)), model);
        if g.issue.is_none() {
            global = g.value;
        }
    }
    if r.handoff.picked {
        global.default_mode = config::input_mode_of(r.handoff.mode);
    }
    cfg.edit_global(|x| *x = global);
    if let Some(b) = r.parts[Part::Meta as usize] {
        let m = config::meta_from(Ok(Some(b)), cfg.slot);
        if m.issue.is_none() {
            cfg.edit_meta(|x| *x = m.value);
        }
    }
    if let Some(b) = r.parts[Part::Profile as usize] {
        let p = config::profile_from(Ok(Some(b)), cfg.slot, model);
        if p.issue.is_none() {
            cfg.edit_profile(|x| *x = p.value);
        }
    }
}
