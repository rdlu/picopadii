---
title: "Control channel"
weight: 8
---

## 8. The control channel, version 2

gamepadii is ours, so the protocol is ours. gamepadii is a sister
project: the two repositories agree on changes in a joint session, and
`pad-proto` is the shared spec. What gamepadii asks for is in its
`docs/research/new-firmware-wishlist.md`. The rules that stay:

- In a console mode, the console sees the identity byte for byte. No new
  interface, no new string, no new endpoint.
- Nothing slow runs in a USB control callback.
- Any change that does not need a restart happens live and RAM only
  unless the host asks to save. Nothing saves to flash as a side effect,
  a hotkey included.

### 8.1 Two transports, one protocol

| Transport | When | Speed | What it is for |
|---|---|---|---|
| **EP0 channel** | every mode, while the user plays | control transfers of up to 512 bytes, tens of KB/s | everything gamepadii does each day: status, profiles, sections, transactions, events, the learn tools |
| **Config identity** | a dedicated boot mode (replaces web-config) | bulk endpoints, hundreds of KB/s | firmware update, full backup and restore, Windows and macOS, a WebUSB page later |

The EP0 channel is the main transport. On Linux a device-level vendor
request needs no interface claim, so the kernel driver (xpad, usbhid)
stays bound and the pad keeps working (gamepadii
`docs/design/control-channel.md` §2.2). On Windows a program cannot send
it to a device that xusb22 or HID owns, so Windows uses the config
identity.

The config identity is a vendor-class interface with two bulk endpoints,
plus WebUSB and MS OS 2.0 descriptors so Windows binds WinUSB with no
driver install. It is a normal USB identity in the table of §5; it has
no network stack.

Changed 2026-10-26 (see §8.11): the PC identities get a vendor
interface for the channel in M2, and EP0 stays for the direct reads and
for the console identities.

### 8.2 The link and the framing

**Setup packet.** The same shape as the fork's v1: `bmRequestType`
`0xC0` (IN) or `0x40` (OUT), `bRequest 0x47`, `wIndex 0x50nn`. One HELLO
probe then finds a fork pad and a picopadii pad; the reply magic and the
major version tell them apart. The v1 safety rules stay: a magic plus the
echo of a host nonce, a session token in each OUT, no OUT before a valid
HELLO. They are still necessary, because the XInput identity borrows
`045e:028e`, the ID of real Xbox 360 pads.

The cost of a request is the number of USB round trips (about 1 ms each
through Linux usbfs, an estimate), not the encoding (microseconds). So
there are two kinds of request (proposed by gamepadii, 2026-10-25):

**Direct reads: one IN transfer.** The argument is in `wValue` (and the
low byte of `wIndex` if necessary). The pad answers at once with a copy
of data that is already in RAM: `Hello`, `Status`, `Events { since }`
(the seq in `wValue`), `InputState`. These reads only copy, so they keep
the callback rule. A direct read needs a valid HELLO first (except
HELLO itself), but no token, as in v1. Data that core 0 writes while the
USB handler reads it (the event ring, the input state) must be safe to
read at any time: if the USB handler and the input loop are tasks of the
same core 0 executor, they cannot interrupt each other; if the USB
handler runs at interrupt priority, use a seqlock or a double buffer.

**Submit, then collect: for writes and slow work.** `Begin`, `Put`,
`Apply`, `Save`, `Revert`, `SetProfile`, `SetMode`, `Restart`,
`FactoryReset`, and every read that needs work on core 0 (for example
`GetSection`, which encodes a section into a buffer).

1. `OUT` carries one request: an 8-byte header (token `u32`, seq `u16`,
   flags `u16`) and the CBOR message, at most 512 bytes.
2. The USB handler only copies the request into a queue. The core 0 loop
   does the work at a safe point (§6.5 step 8).
3. `IN` collects the reply for that seq. If the work is not finished, the
   reply is `Pending` and the host asks again.

embassy-usb must answer an IN at once, with no blocking, so this shape
keeps the callback rule by construction.

**Safe retries.** The pad keeps the reply to the last seq. A request with
the same seq again returns that reply and does not do the work again.
This matters for `Apply`, `Save` and `Restart` after a host timeout.

**Large data.** A section over 512 bytes moves in parts, by offset. A
transaction ends with the length and a CRC-32 of all staged data, so a
host bug cannot reach the flash.

On the config identity the same header and messages go over the bulk
endpoints, with no 512-byte limit.

### 8.3 Messages

Rust types in `pad-proto`, encoded as CBOR with `minicbor`. The groups:

- `Hello { nonce } → { magic, major, minor, capabilities, build_id,
  token, board, model_id, model_hash, modes }`. `build_id` is the git
  hash plus a dirty flag; it changes with each fix.
- `Status → { mode, profile, flags, uptime, change_counter, last_result }`.
  waybar compares `change_counter` and reads more only when it changed.
- Sections: `GetSection { id, offset }` for the model, the board
  defaults, each profile, the global settings.
- Transactions: `Begin`, `Put { section, offset, bytes }`,
  `Apply { target: Ram | Flash, len, crc }`, `Save` (RAM to flash),
  `Revert` (flash to RAM, with no restart). Each reply that changes
  something says its effect: `Live`, `NeedsRestart` or `Reenumerates`.
- Profiles: `ListProfiles → [{ id, name, hash }]`, `SetProfile { n,
  persist }`, and the RAM-only game slot. The pad computes the hash of
  each stored profile and returns it after each write; gamepadii keeps
  that value and does not compute its own. Then a different hash always
  means that the profile on the pad changed.
- `InputState`: the full state now (keys held, logical buttons, sticks,
  triggers). The host reads it after a gap in the event seq.
- `SetMode { mode, one_boot }`, `Restart { into: Pad | ConfigIdentity |
  Bootsel }`, `FactoryReset { confirm_token }`.
- `Events { since: seq }` (§8.5).
- Learn and test tools: `Identify { key }` (blink the LED under a key),
  `HeldPins`, `AdcSample { pin }`.
- `Log` and `CrashRecord`: a structured event log (not `defmt` frames,
  which need the ELF of that exact build), and the panic message and
  reset reason from RAM that survives a reset.

**Errors** are structured: a code, the section, and the path of the
field, for example `profile[3].hotkeys[2]: key not on this model`.

### 8.4 Encoding and evolution

The firmware, gamepadii and the flash records are each a different
version on a user's desk. Syncing the two projects does not sync what is
installed. So the encoding must have tagged fields. CBOR with `minicbor`
(decided 2026-10-25) gives that with no code generation: the domain
types are the wire types and the record types.

Rules:

- Each field has a fixed index (`#[n(k)]`). An index is never reused;
  a removed field leaves its index unused.
- Each setting field is optional. A write changes only the fields that
  are present. "Not sent" never means "zero".
- A new feature is a new field or a new message, and a new capability.
  Capabilities are a CBOR set of small numbers, not a fixed bitmap, so
  they do not run out. A host uses a message only when `Hello` lists its
  capability.
- Logical buttons on the wire have neutral names, the Linux gamepad
  names (`south`, `east`, `west`, `north`, `tl`, `tr`, `tl2`, `tr2`,
  `select`, `start`, `thumbl`, `thumbr`, `mode`, and `misc1` for the
  capture key), not B1/B2. The bit positions in the frame stay as today.
- Every list and string has a fixed maximum length (`heapless`), so each
  buffer has a size known at build time and the firmware needs no
  allocator.
- `pad-proto` ships golden byte fixtures for each message. Both
  repositories test against them.

**The CDDL spec (decided 2026-10-25).** A client in another language
(a Python script, a web page, a third-party tool) must be possible. CBOR
has a library in every common language; what such a client needs is the
schema. `pad-proto` ships a CDDL file (RFC 8610) that lists every
message, field index and type. The Rust types stay the source of truth:
CI checks that each golden fixture validates against the CDDL, and that
the CDDL covers each Rust type, so the spec cannot drift from the code.
A browser page can also use `pad-proto` compiled to WebAssembly.

We considered postcard (no field tags, so each schema change needs
versioned decoders) and protobuf (tagged, but a `.proto` file, generated
types and conversion code in the firmware). Protobuf's advantage is
generated classes for clients in other languages; CBOR plus the CDDL
spec and the fixtures covers that need with less firmware code.

### 8.5 Events

On EP0 the pad cannot push. It keeps one ring of events, each with a
`seq` and a time in µs: an input edge (with the time the report was
queued), profile changed, setting changed, restart pending. An input
edge gives both sides: the key ID and the logical result.
`Events { since }` returns a batch; a gap in `seq` shows lost events,
and the host then reads `InputState` to resync.
The TUI polls each 10–15 ms while a live screen is visible. On the
config identity the same events stream. gamepadii's `InputStream` hides
the difference.

### 8.6 USB IDs

Decided 2026-10-25: **pid.codes test IDs while the project is private.**
pid.codes gives open-source projects a free product ID under its vendor
ID `0x1209`, and keeps `0x0001`–`0x0010` as shared test PIDs. Anyone can
use a test PID, so it is not unique to us, but it is free, needs no
public request, and is not the ID of a real product.

| Identity | VID:PID |
|---|---|
| HID gamepad | `1209:0001` |
| Keyboard | `1209:0002` |
| Learn identity | `1209:0003` |
| Config identity | `1209:0004` |

Each identity has its own PID, because Windows keeps the driver choice
for each VID:PID. The console identities and XInput keep the IDs that
their hosts expect (XInput: `045E:028E`).

When the project goes public, we can ask pid.codes for our own PIDs (a
pull request on its GitHub repository). It is their decision, not
certain: they need a public repository with an OSS licence, and for a
software-only project they "may ask for further justification as to
why you need a PID ... instead of allowing end-users to request their
own"; several PIDs need a justification too. Their page says nothing
about firmware for closed commercial hardware such as the Haute42
boards (checked by gamepadii on pid.codes/howto, 2026-10-26). If they
accept, we move to them.

Confirmed by the owner 2026-10-26: XInput and the console identities
borrow the IDs that their hosts expect. HID, keyboard, learn and config
keep the test PIDs while private, and we apply to pid.codes when public.
If pid.codes refuses, we decide then, but not with a borrowed ID of an
unrelated product (GP2040-CE's Silicon Labs `10C4:82C0`) or the
unregistered `CAFE` vendor. Detection does not depend on the IDs
(§8.11). gamepadii's udev rule then
matches only our pads.

For comparison, GP2040-CE has no ID of its own: each mode borrows a real
product's ID (Silicon Labs `10C4:82C0` for HID, HORI `0F0D:0092` for
Switch, Sony and Razer IDs for PlayStation), and the keyboard and
web-config modes use `CAFE`, the unregistered TinyUSB example vendor.

### 8.7 Version guardrails: who does what

A user can have any firmware with any gamepadii, and flash records from
an older or a newer firmware. The rule for the split: **the firmware
tells the truth about itself and refuses what is unsafe or invalid; the
host knows about many firmwares and decides what to do with the user.**
The firmware never depends on a check that only the host does.

**In the firmware (this repository):**

1. **Self-description.** `Hello` gives major, minor, capabilities,
   `build_id`, `model_id` and `model_hash`. The firmware speaks one major
   version only.
2. **Capabilities are the only feature switch.** A fix that changes
   behaviour a host depends on adds a capability. The aim: a host never
   needs a table of picopadii builds with known problems. A capability
   cannot fix a build that users already have, so gamepadii keeps a
   minimal deny list by `build_id` for a bad release (gamepadii item 3).
   Each entry in that list is a firmware bug to fix.
3. **Validation of every write**, whatever the host checked before:
   ranges, keys that exist on the model, hotkeys and boot keys that do not
   lock the user out of BOOTSEL (§6.7), sizes, the CRC of a transaction.
   A failed transaction changes nothing.
4. **No silent loss in a write.** A newer host can send a field that this
   firmware does not know. The firmware does not apply the write as if it
   were complete: the reply lists the paths of the fields it did not
   apply (`ignored`). The host decides what to tell the user.
5. **No silent loss in flash.** Each record keeps the schema minor of
   the firmware that wrote it. After a downgrade, an older firmware reads
   a newer record and skips the fields it does not know. If it then saved
   that record, the newer settings would be lost. So it refuses a save
   over a record from a newer minor, unless the host sends `force`, and
   `Status` shows a flag "config from a newer firmware".
6. **Confirmation for destructive commands.** `FactoryReset` and a save
   with `force` need a confirmation token from a previous reply. A
   command needs a session token from `Hello`.

**In gamepadii:**

1. **Backend selection.** One HELLO probe; the magic and the major choose
   the `gp2040` backend (channel v1) or the `picopadii` backend (v2). An
   unknown major means read-only status at most, and a message to update
   gamepadii.
2. **Feature gating by capability.** The UI shows only what the pad can
   do. For picopadii, gamepadii does not compare version numbers.
3. **The quirk table for GP2040-CE** (the `git describe` checks, the
   `getConfig` fix, the two firmware lines) stays in the `gp2040` backend.
   The `picopadii` backend has no quirk table, only the minimal deny
   list of bad releases by `build_id` (firmware guardrail 2).
4. **Telling the user what to do:** update gamepadii, update the
   firmware, the right UF2 for the board, what a downgrade means.
5. **The `ignored` list and the "newer config" flag:** turn them into
   warnings and choices for the user.
6. **Profiles across models and versions:** a library profile that names
   a key the model does not have, or a field the firmware does not know,
   is applied without it, with a warning.
7. **Backups** record `build_id` and `model_id`. A restore to another
   version or model warns first.
8. **Checks before a write** are for a better message only. The firmware
   checks again.

**Shared (`pad-proto`):** the golden fixtures of each released minor stay
in the crate. CI tests the current gamepadii against the fixtures of
every released firmware minor, and the current firmware against records
and messages from older minors.

### 8.10 The M2 message set (joint session draft, 2026-10-26)

Draft from the joint session with gamepadii, with its review of the same day. It refines §8.2 and §8.3;
where they differ, this section wins. Field indexes are fixed when the
`pad-proto` fixtures are committed.

**Where it lives.** `pad-proto` is a crate in this repository.
gamepadii uses it as a path dependency while both are local. Its MSRV
is gamepadii's `rust-version` (1.99). No public gamepadii text names this
repository until it is public.

**Direct reads** (one IN transfer, no token, data already in RAM):

| Message | `wValue` | Reply |
|---|---|---|
| `Hello` | host nonce | magic, major 2, minor, capabilities, `build_id`, token, board ID (the flash unique ID), board name, `model_id`, `model_hash`, the key count, the modes this build has, the profile slot count (16), the max name length (16 bytes) |
| `Status` | – | mode, active profile slot, flags (unsaved, system layer open, newer config, game slot active), uptime, `config_gen`, `profiles_gen`, last result |
| `ListProfiles` | first slot | up to 16 × `{ slot, name, enabled, hash }`, empty slots left out; the pad keeps the hashes in RAM (computed at boot and after each write) |
| `Events` | `since` seq | a batch of events (§8.5): input edges (the key ID and the logical result), and profile changed, mode changed, system layer opened or closed, `config_gen` changed, game slot cleared |
| `InputState` | – | keys held (a `u64` mask by key ID), logical buttons (a `u64` mask; the bit-to-name table is fixed in `pad-proto`, no strings on the wire), D-pad. The field indexes of the sticks and triggers are reserved now; the S16 sends none. A model with more than 64 keys gets a list form in a new field |

**Names and hashes.** A profile name is at most 16 bytes of UTF-8. The
pad refuses a longer name (2xx) and never truncates it; gamepadii
shortens on a character boundary and keeps the full name in its
library. The profile hash covers the encoded profile content **without**
the name and the `enabled` flag, so a host can tell "content changed"
from "renamed or enabled only". `pad-proto` defines the hash (CRC-32 of
those bytes) and has fixtures for it. There is no modified time: the
pad has no clock.

`config_gen` goes up on each change of the config in RAM;
`profiles_gen` goes up only when a profile's name, slot or content
changes. The TUI reads `ListProfiles` only when `profiles_gen` changed.
waybar reads `Status` only: one direct read per run.

**Submit, then collect** (`OUT` with the token, then `IN` until the
reply is not `Pending`):

- `GetSection { id, offset }`: `id` is `Global`, `Profile(n)`,
  `GameSlot`, or `Model`. `Model` is the model data: keys with ID, name,
  position, size and printed labels, and the plate. A host can draw the
  pad with no board file.
- The transaction: `Begin { expect_config_gen }`, `Put { section,
  offset, bytes }`, `Apply { len, crc }`, then `Save` if the host wants
  it kept. `Begin` fails with a 3xx "config changed" when the gen is not
  the expected one (the system layer or a hotkey changed the config
  meanwhile); the host reads again. This is an optimistic lock.
  `Apply` checks the CRC, validates, and makes the staged sections live
  in RAM; it does not write flash. `Save` writes the RAM config to flash
  (the sections that changed), the same step as the save key on the
  pad. `Revert` reloads the RAM config from flash. The `GameSlot`
  section is RAM only: `Save` never writes it.
- Slots: `ClearProfile { slot }` and `SetProfileMeta { slot, name,
  enabled }` (each field optional), without a full profile write. Both
  change RAM; `Save` keeps them.
  gamepadii's play start writes it, play stop clears it
  (`ClearGameSlot`), and a restart clears it too.
- `SetProfile { slot, persist }`, `SetMode { mode, one_boot }`,
  `Restart { into }`. `FactoryReset { confirm_token }` has its own
  capability; gamepadii does not send it in M2.

**Errors.** A stable `code: u16` and an optional short text and field
path. Code groups: 1xx transport and framing (bad token, bad seq, too
large), 2xx validation (a key not on the model, a value out of range,
a bad CRC), 3xx state (busy, newer config, needs a restart), 4xx
storage (flash full, write failed). gamepadii maps the groups to its
exit codes (4 transport, 5 user action).

**Rates.** The TUI live screens poll `Events` each 10–33 ms and `Status`
each 100 ms. The event ring holds at least 64 events (about 1 s of fast
play); after a gap the host reads `InputState`.

**Import from GP2040-CE** (§7.3). gamepadii already reads the whole fork
config (channel v1.6 `READ_CONFIG`, plus the per-profile reads), so fork
item 1 does not block M2. gamepadii keeps the fork's config as an
opaque blob, and its import reads the decoded web-config JSON of the
backup. Proposed by gamepadii; the owner said yes to both (2026-10-26,
in the gamepadii session):

- An import from a raw `picotool save` dump (no gamepadii backup) needs a
  protobuf decoder: in gamepadii's `gp2040` backend, behind a feature.
  Never in the firmware (§7.3).
- Our flash tool refuses, or warns, until gamepadii has a backup that it
  can import.

### 8.11 The transport in M2 (2026-10-26)

The owner asked for the best transport, not the fork's shape. gamepadii
adapts its backend; compatibility with the fork is not a goal. Its needs
without a shape: input at a 33 ms frame or better with no lost presses,
a status change seen in 100 ms or less, a cheap one-shot status for
waybar, safe retries, an optimistic lock, and no unbind of the kernel
gamepad driver on Linux.

**The PC identities (XInput, HID, keyboard) get a vendor interface**:
class `0xFF`, one interrupt IN and one interrupt OUT endpoint (64 bytes,
1 ms), with MS OS 2.0 descriptors so Windows binds WinUSB to that
interface only. The pad pushes events on the IN endpoint as they
happen; requests and their replies use the same framing as §8.2, with
no 512-byte limit and no `Pending` polling. A host claims only this
interface, so xpad, usbhid and xusb22 keep theirs. This also gives
Windows the channel in M2, with no restart into the config identity.

- **Why not EP0 polling for events:** a poll each 10–33 ms costs the pad
  a control transfer each time and adds up to one poll period of delay.
  A push costs nothing when nothing happens.
- **EP0 stays** in every identity for the direct reads (`Hello`,
  `Status`): waybar opens nothing and claims nothing, it sends one
  control transfer. In the console identities (Switch) EP0 is the whole
  channel, as in §8.2, because a console may reject an extra interface.
- **Risk:** the XInput identity then has five interfaces, not the four of
  the capture. The descriptor tests change, and Windows and Linux must
  pass again with the fifth interface (M2 hardware round). If a host
  rejects it, the vendor interface becomes a build option and that
  identity falls back to EP0.

**The setup packet is our own**, not the fork's `0x47` / `0x50nn`.
One HELLO that finds both firmwares was the only reason to keep it.
gamepadii probes the new firmware first and the fork second; an unknown
vendor request stalls at once, so the second probe costs about 1 ms.
The values are fixed in `pad-proto`, next to the MS OS 2.0 vendor code
(they must differ).

**Notes from gamepadii's review (2026-10-26):**

- The vendor interface uses a subclass and a protocol that no driver
  matches: not `0x5D` (xpad's Xbox 360 match, protocols `0x01`, `0x03`,
  `0x81`) and not `0x47` (the Xbox One path, with `0xD0`). The values
  are in `pad-proto`, and a vpad test checks that xpad binds only its
  own interfaces with the fifth one present.
- gamepadii probes only devices that are candidates by VID:PID (our test
  PIDs `1209:0001`–`0004`, the borrowed IDs, the fork's). On shared or
  borrowed IDs the match stays "likely" until `Hello` confirms it.
- **A passive signature, before any vendor request.** VID:PID never
  proves the pad (XInput and the console identities borrow real IDs).
  In the PC identities gamepadii reads sysfs: the fifth interface's
  class, subclass, protocol and its interface string (a fixed text in
  `pad-proto`). Then it sends `Hello` only to confirm and to read the
  version. A real Xbox 360 pad never gets a vendor request. In the
  console identities (no fifth interface) gamepadii sends one EP0
  `Hello`; a fixed serial-string pattern is a second passive hint if the
  console accepts it (to test on the Switch 1 and 2).
- The udev rule for the new interface is gamepadii's (usbfs is per
  device, so the rule shape stays; it adds the test PIDs). The owner
  installs it.

### 8.8 The plan by milestone

| Milestone | Transport |
|---|---|
| M1 | none; the learn identity is read through hidraw |
| M2 | the vendor interface in the PC identities and EP0 (direct reads, console identities) with the M2 message set (§8.10, §8.11); a `picopadii` backend in gamepadii next to the `gp2040` backend |
| M4 | the config identity (firmware update, full backup and restore) |

### 8.9 The platforms gamepadii runs on

gamepadii is Linux-only today, and the Tauri GUI comes later. Until it
exists, a Windows or macOS user of our firmware can only use the hotkeys
and the OLED menu. A tiny WebUSB page (served from gamepadii.dlu.one,
not from the pad) is the cheapest cross-platform fallback and reuses
`pad-proto` compiled to WebAssembly. Keep it in mind; do not build it
first.
