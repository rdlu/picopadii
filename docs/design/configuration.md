---
title: "Configuration"
weight: 7
---

## 7. Configuration

### 7.1 Schema

A Rust struct tree, derived from today's `Config` but cleaned:

- no deprecated fields, no migration booleans, no "zapped on write"
  PS4 private key fields in the exported form
- one `schema_version: u16` at the top
- `model_id`: the model of this pad (§6.7); the board's default model
  until the user chooses one
- profiles as a list of up to 16 slots (decided 2026-10-25). A profile
  is about 300–600 bytes of CBOR, so 16 use less than 10 KB of the
  storage. The profile-cycle hotkey goes only through the slots marked
  enabled; the OLED menu can choose any slot. gamepadii decides how many
  slots it fills. The RAM-only game slot is in addition to the 16.
- the lights, layouts and splash as references to board presets when
  they are unchanged, and as full data only when the user changed them
  (this keeps a typical config under 4 KB)
- per-identity sections only for the identities we build

### 7.2 Codec and storage

- Encoding: CBOR with `minicbor` (decided 2026-10-25, see §8.4). Each
  field has a fixed index (`#[n(1)]`), so a firmware reads the records of
  an older or a newer firmware: an unknown field is skipped, a missing
  field is "not set". The same Rust types are the config in RAM, the
  flash records and the channel messages. No migration code is needed
  for an added field.
- Flash: a key-value map over the last 64 KB of flash with
  `sequential-storage` (§10.5). One key per config section, so a profile
  save rewrites one small record. The crate gives wear levelling, a CRC
  per record and power-fail safety. The hand-written alternative is two
  slots with a generation counter; it is simpler to reason about, but it
  rewrites everything on each save and it is more code to test. The
  draft takes the crate.
- The PS4 key material (if a user has it) is a separate record, never
  exported over the channel.

### 7.3 Import from GP2040-CE

Decided 2026-10-25: **no import tool, and no protobuf in the firmware.**
The user's profiles go into the gamepadii profile library on the computer
(`gamepadii library pull`, KDL files), and gamepadii writes them to the
new firmware. Global settings (LEDs, OLED, hotkeys, add-ons) are not
carried over; the user sets them again in gamepadii.

Decided 2026-10-25: **the firmware does not keep the old config.**
Flashing a UF2 does not erase the 32 KB at `0x101F8000`, but the firmware
owns that range: at the first boot it finds no valid storage there and
formats it. The backup is the user's job, before the flash:

Our flashing tool and our docs say this before a first flash over
GP2040-CE:

1. Run `gamepadii library pull`, to keep the profiles.
2. For a way back to GP2040-CE, also keep a full backup: `gamepadii
   backup`, a web-config backup, or `picotool save -r 0x101F8000
   0x10200000 old-config.bin` in BOOTSEL.

The text below is the earlier plan, an import in the firmware. It stays
as a reference only.

On first boot, if neither slot is valid and the 32 KB at `0x101F8000` end
with the magic `0xD2F1E365` and the CRC matches, decode the nanopb
`Config` and convert what we keep: profiles, hotkeys, keyboard map,
gamepad options, the LED options and animation profiles, the display
options, the analog options. Then write our slot. The user keeps their
settings. This is the only place where a protobuf decoder is needed; a
minimal one for proto2 varints, strings and submessages is small.

### 7.4 Hotkeys and the Fn key

Decided 2026-10-25. Profiles own their hotkeys (gamepadii wish 8), so a
profile could remove the hotkey that leaves it. To prevent that, the
system functions live on one **Fn key**, outside every profile. On the
S16 the Fn key is the turbo key (GPIO 14 in GP2040-CE data; in the board
file as `turbo` since 2026-10-25, not yet checked on the S16; the learn
wizard confirms it). This follows the fork today, where a hold
of the turbo key opens the menu.

The model says which key is the Fn key. Newer Haute42 models have a
dedicated one: the Emotion-17 has an Fn key at the top left with Turbo
next to it (owner, from photos, 2026-10-25). There the Fn key is only
Fn, and Turbo is a normal key that a profile maps (to turbo by
default). On a model like the S16, with no Fn key, the Turbo key
doubles as Fn, and its tap is turbo.

The Fn key is a tap-hold key:

| Gesture | Action | Stored |
|---|---|---|
| Hold for the long-hold time | the **system layer**: the OLED menu, profile switch, BOOTSEL, go to a safe profile | global, never in a profile |
| Fn + Start (the keys at the two ends of the top row) | opens the system layer at once | global |
| Hold for less, with other keys | the **shift layer**: Fn + key gives an action, for example turbo on that key, SOCD, LEDs, a keyboard key | each profile |
| Tap alone | an assignable action; turbo by default | each profile |

- The long-hold time is a global setting. The default is **5 s**
  (changed from 2 s on 2026-10-25): Fn + Start is the fast way, and a
  long default keeps a slow shift-layer hold from opening the menu.
- A tap is known only when the key goes up before the long-hold time. So
  the tap action always comes late. gamepadii must not offer a game
  button for the tap, or must offer an "immediate" mode that has no tap
  and no long hold (then the fallback combo below opens the system
  layer).
- A model with no Fn key uses a fallback combo (S1 + S2 held) for the
  system layer. Until the model is confirmed, only the keys that every
  model of the board has open the system layer (§6.7).
- A profile cannot change the system layer. It can change only the tap
  and the shift layer.

**The system layer** (decided 2026-10-25, except the fixed key
assignments, which are a proposal). While the layer is open, the pad
sends a neutral report to the host (no buttons, sticks centred), so
nothing reaches the game. The OLED draws the pad from the model data
with the label of each key.

*Fixed keys* (the function-key row; not configurable; every Haute42
model has these keys):

| Key | Xbox / PS name | Action in the system layer (proposal) |
|---|---|---|
| S2 | Start / Options | close the layer (Fn + Start opens it) |
| S1 | Back / Share | back one level in the OLED menu |
| A1 | Guide / PS | open the full OLED menu; confirm inside it |
| A2 | Capture / Touchpad | save: write the current settings to flash |

The save key is the only way to keep a change without a computer,
because nothing saves to flash as a side effect: quick changes are RAM
only until saved. BOOTSEL and factory reset are only in the full menu,
with a confirmation.

*Quick functions* (the large keys; global; gamepadii can change them;
the defaults come from the model data). Decided 2026-10-25. When the
layer opens, all large keys are quick functions; the D-pad keys move a
selection only inside the full menu (opened with Guide/PS).

Default layout for the S16 and the S13. It uses only keys that both
models have, so the same defaults work on both:

```
 Right hand, top row:     X/□      Y/△      RB/R1    LB/L1
                         Fav 1    Fav 2    Fav 3    Fav 4

 Right hand, bottom row:  A/×      B/○      RT/R2    LT/L2
                         Colour−  Colour+  Bright−  Bright+

 Left hand:  extra Up  = input mode (picker)
             Left      = SOCD mode (cycle)
             Down      = D-pad mode (cycle)
             Right     = LEDs on/off
             thumb Up  = LED effect (cycle)

 Free on the S16: the second L3, L3, R3 (the S16-only keys)
```

- SOCD and the D-pad mode are cycle keys: one press goes to the next
  mode. After a cycle key, the OLED shows the new value (for example
  "SOCD: last wins").
- Favorite profiles: four keys, each goes to one profile slot.
- By default the layer closes after one quick function; a global setting
  keeps it open for several changes.

**The input mode picker.** A change of input mode makes the pad
re-enumerate (it leaves the bus and comes back as another device), so it
is not a cycle key. The input mode key opens a picker: the OLED shows one
mode on each large key (XInput, HID, Keyboard, Switch, …), and a press
on a mode's key switches to it. The new mode lasts until the next
plug-in, as the fork's one-boot mode; the save key makes it the default.
Two other ways stay: a key held at plug-in (M1, it does not change the
saved default) and gamepadii (`SetMode`).

**Boot keys** (decided 2026-10-25, built in M1, `pad-rp/src/profile.rs`). Hold one
key while you plug in the pad; the pad starts in that mode for this boot.
With no key held, the pad starts in the default mode of the profile
(XInput in the compiled profile).

| Key (Xbox / PS name) | Input mode | USB ID |
|---|---|---|
| B1 (A / Cross) | Switch (HORI) | `0F0D:0092` |
| B2 (B / Circle) | XInput | `045E:028E` |
| B3 (X / Square) | HID gamepad | `1209:0001` |
| R2 (RT / R2) | keyboard | `1209:0002` |
| R3 (decided 2026-10-25) | learn (button *n* is GPIO *n*, for the learn wizard, §6.7) | `1209:0003` |

- B1, B2 and B3 are where the GP2040-CE defaults put the same kinds of
  mode (B1 Switch, B2 XInput, B3 the HID mode that GP2040-CE calls
  DInput), and R2 is its keyboard key. A player who comes from the fork
  keeps the habit.
- B4 and R1 stay free: the Haute42 defaults use them for PS5 and Xbox
  One, which are parked (§5).
- R3 is learn mode: it is outside the eight keys that GP2040-CE reads at
  boot (B1–B4, L1, L2, R1, R2), so the platform modes keep all eight (L1
  and L2 stay free for modes to come), and a thumb key (a top-row key on
  the S13) is not held by accident at plug-in.
- No boot key is S1, S2, A1 or A2. S1 + S2 at plug-in is BOOTSEL (it is
  checked first), and S1 + S2 + A1 and S1 + S2 + A2 are the BOOTSEL and
  panic-test combos. All five boot keys are common keys of the board, so
  every model has them.
- Two or more boot keys held at once: the default mode. Other keys held
  do not count.
- After a crash reset the boot keys are not read (the keys may still be
  held from the game), so the pad comes back in the default mode.
- Later the boot keys become profile data (design §6.7: "the default
  pin map, hotkeys and boot keys for this model"), and gamepadii can
  change them.

The layer works like a prefix key in Emacs (`C-x`, then a key), and the
OLED labels are its which-key: they show what each key does now.
