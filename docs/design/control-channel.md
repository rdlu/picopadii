---
title: "Control channel"
weight: 8
---

## 8. The control channel, version 2

**The reference is `crates/padii-proto/PROTOCOL.md`** (and the config
fields: `crates/padii-config/FIELDS.md`). This page holds the design, its
drafts and its history. Where it and the code disagree, the code is
correct (decisions, 2026-10-29).

gamepadii is ours, so the protocol is ours. gamepadii is a sister
project: the two repositories agree on changes in a joint session, and
`padii-proto` is the shared spec. What gamepadii asks for is in its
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

Rust types in `padii-proto`, encoded as CBOR with `minicbor`. The groups:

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
  `select`, `start`, `thumbl`, `thumbr`, `mode`, `misc1` for the
  capture key, and `c`, `gripl`, `gripr` for the Switch 2 Pro
  Controller's C, GL and GR), not B1/B2. The bit positions in the
  frame stay as today.
- Every list and string has a fixed maximum length (`heapless`), so each
  buffer has a size known at build time and the firmware needs no
  allocator.
- `padii-proto` ships golden byte fixtures for each message. Both
  repositories test against them.

**The CDDL spec (decided 2026-10-25).** A client in another language
(a Python script, a web page, a third-party tool) must be possible. CBOR
has a library in every common language; what such a client needs is the
schema. `padii-proto` ships a CDDL file (RFC 8610) that lists every
message, field index and type. The Rust types stay the source of truth:
CI checks that each golden fixture validates against the CDDL, and that
the CDDL covers each Rust type, so the spec cannot drift from the code.
A browser page can also use `padii-proto` compiled to WebAssembly.

We considered postcard (no field tags, so each schema change needs
versioned decoders) and protobuf (tagged, but a `.proto` file, generated
types and conversion code in the firmware). Protobuf's advantage is
generated classes for clients in other languages; CBOR plus the CDDL
spec and the fixtures covers that need with less firmware code.

### 8.5 Events

On EP0 the pad cannot push. It keeps one ring of events, each with a
`seq` and a time in µs: an input edge (with the time it waited in the
pad, `queued_us`, §8.10), profile changed, setting changed, restart
pending. An input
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
| XInput++ (M4) | `1209:0005` |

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

**The product strings** (owner, 2026-11-02). In our own gamepad
identities, HID and XInput++, the product string is the pad's
effective name (§7.1): `Pad do Rodrigo`, or `Haute42 S16 9AB9`. The
keyboard identity has the name and ` Keyboard`, so the host's list of
keyboards says what the device is (at most 49 bytes, far below the 126
UTF-16 units of a string descriptor). The learn identity keeps
`picopadii (S16) Learn` (2026-10-27): it is the learn tool's identity,
not the user's pad. The config identity (not used by the firmware yet)
keeps `picopadii Config` in padii-identity. The borrowed identities
(XInput, the Switch Pro, the Switch 2 Pro, HORI) keep the strings of
the product they copy. The firmware reads the name at boot, before the
USB starts, so a rename shows in the product string after the next
plug-in. The host probe (`padii_client::probe`) never reads the product
string: a user's name cannot break the detection.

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
   A failed transaction changes nothing. No write makes learn mode the
   mode at plug-in (owner, 2026-10-28): learn mode has no channel and
   no Fn layer, so no host could undo it. `SetMode { learn, one_boot:
   false }`, a global `default_mode` of learn and a profile `mode` of
   learn fail with `200` and the field's path; learn for one boot stays.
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

**Shared (`padii-proto`):** the golden fixtures of each released minor stay
in the crate. CI tests the current gamepadii against the fixtures of
every released firmware minor, and the current firmware against records
and messages from older minors.

### 8.10 The M2 message set (joint session draft, 2026-10-26)

Draft from the joint session with gamepadii, with its review of the same day. It refines §8.2 and §8.3;
where they differ, this section wins. Field indexes are fixed when the
`padii-proto` fixtures are committed.

**Where it lives.** `padii-proto` is a crate in this repository.
gamepadii uses it as a path dependency while both are local. Its MSRV
is gamepadii's `rust-version` (1.100 since 2026-12-11). No public gamepadii text names this
repository until it is public.

**Direct reads** (one IN transfer, no token, data already in RAM):

| Message | `wValue` | Reply |
|---|---|---|
| `Hello` | host nonce | magic, major 2, minor, capabilities, `build_id`, token, board ID (the flash unique ID), board name, `model_id`, `model_hash`, the key count, the modes this build has, the profile slot count (16), the max name length (16 bytes) |
| `Status` | – | mode, active profile slot, flags (unsaved, system layer open, newer config, game slot active), uptime, `config_gen`, `profiles_gen`, last result; since 2026-10-28 the unsaved sections, the next restart's mode, the default mode, `presets_gen` and `channel_gen` (see "Status for syncing") |
| `ListProfiles` | first slot | up to 16 × `{ slot, name, enabled, hash }`, empty slots left out; the pad keeps the hashes in RAM (computed at boot and after each write) |
| `Events` | `since` seq | a batch of events (§8.5): input edges (the key ID and the logical result), and profile changed, mode changed, system layer opened or closed, `config_gen` changed, game slot cleared |
| `InputState` | – | keys held (a `u64` mask by key ID), logical buttons (a `u64` mask; the bit-to-name table is fixed in `padii-proto`, no strings on the wire), D-pad. The field indexes of the sticks and triggers are reserved now; the S16 sends none. A model with more than 64 keys gets a list form in a new field |

**Names and hashes.** A profile name is at most 16 bytes of UTF-8. The
pad refuses a longer name (2xx) and never truncates it; gamepadii
shortens on a character boundary and keeps the full name in its
library. The profile hash covers the encoded profile content **without**
the name and the `enabled` flag, so a host can tell "content changed"
from "renamed or enabled only". `padii-proto` defines the hash (CRC-32 of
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

#### As built (M2 part C, host side, `crates/padii-proto`, 2026-10-26)

Updated the same day with gamepadii's review of the crate (clients and
replies, the 5xx group, the LED preset messages, `SectionReader`,
`HelloHead`, `IDENTITIES`). Nothing was released, so the fixtures were
rewritten where the wire changed. The follow-up agreed with gamepadii
(one host program on the PC, a 2-slot reply cache, `306 ReplyEvicted`,
`Done.ignored_more`, the token as a guard) added two fixtures and
changed none.

The crate is `no_std` with no allocator, and the firmware will use the
same code. It has the constants, the framing, the messages, the error
codes, the session state machines, the CDDL spec and the golden
fixtures. The firmware side is below ("As built (M2 part C, firmware)"). MSRV
1.100, the workspace's `rust-version`, the same as gamepadii's.

**Constants** (`padii_proto::usb`, `padii_proto`):

| What | Value | Why |
|---|---|---|
| `bRequest` of the channel | `0x70` | not the fork's `0x47`, so neither firmware takes the other's probe; an unknown request stalls at once |
| `wIndex` | `0x70nn`, `nn` the op | not the fork's `0x50nn` |
| MS OS 2.0 vendor code | `0x71` | must differ from the channel's request |
| WebUSB vendor code | `0x72` | kept for the config identity (M4) |
| Vendor interface class, subclass, protocol | `0xFF`, `0x70`, `0x02` | see below; the protocol byte is the major |
| `iInterface` | `pad-proto control channel` | the passive signature; never changes with the version |
| Interrupt endpoints | 64-byte packets, 1 ms | §8.11 |
| The host's IN read | 576 bytes (`HOST_READ_LEN`) | longer than any frame, so the short packet ends each read; see below |
| `HELLO_MAGIC` | `0x50414450` (`PADP`) | |
| Version | major 2, minor 0 | the fork's channel is 1 |

Why the class codes are safe: Linux binds a driver to a vendor-class
interface only through a match on that class. The `modules.alias` of
Linux 7.3 (checked 2026-10-26) has no driver that matches class `0xFF`
for any vendor. On our vendor IDs (`1209`, `045E`, `0F0D`), only xpad
matches it: subclass `0x5D` with protocol `0x01` or `0x81` (`1209` is
there for the Ardwiino pads), and subclass `0x47` with protocol `0xD0`
(`045E` and `0F0D`). No entry has subclass `0x70`. usbhid matches
class `0x03` only. On Windows, xusb22 matches
`Class_FF&SubClass_5D&Prot_01` and the `XUSB10` compatible ID, and
xboxgip matches subclass `0x47`. WinUSB binds our interface through its
MS OS 2.0 compatible ID.

**EP0** (`padii_proto::ep0`): `bmRequestType 0xC0` (IN) or `0x40` (OUT),
`bRequest 0x70`.

| `wIndex` | Direction | `wValue` | What |
|---|---|---|---|
| `0x7001` | IN | host nonce | `Hello` |
| `0x7002` | IN | 0 | `Status` |
| `0x7003` | IN | first slot | `ListProfiles` |
| `0x7004` | IN | `since` seq | `Events` |
| `0x7005` | IN | 0 | `InputState` |
| `0x7014` | IN | first slot | `ListLedPresets` |
| `0x7015` | IN | kind, first entry × 256 | `ListChoices` (2026-10-29) |
| `0x7020` | OUT | 0 | Submit: one request frame |
| `0x7021` | IN | seq | Collect: the reply, or a Pending frame |

**Framing** (`padii_proto::frame`): an 8-byte header (token `u32`, seq
`u16`, flags `u16`, all little-endian), then one CBOR message
`[id, body]`. A frame is at most 512 bytes on both transports, so the
firmware's buffers have a fixed size (a new capability can raise this on
the vendor interface later). Flags: 1 reply, 2 pending (a header with no
message), 4 event (a push: seq 0, token 0). A request with an unknown
flag is refused (`106`). A direct read's reply has token 0 and seq 0.
Seq 0 is never a submitted request's.

**64-byte packets.** A frame goes out as 64-byte packets, and a short
packet ends it: a zero-length packet when the length is a multiple of
64. This is how USB ends a transfer, so a host reads one frame with one
transfer of 512 bytes (libusb, WinUSB and WebUSB all complete a
transfer on a short packet). It needs no length bytes, and it resyncs:
a reader that starts in the middle of a frame gets a tail that does not
decode, and its next transfer starts at a frame. A length prefix would
need a marker in each packet for that. `Packets` splits a frame,
`Reassembler` joins one (it drops a frame over 512 bytes and reads the
next one).

**The host reads 576 bytes at a time** (`HOST_READ_LEN`, nine packets),
not 512. A frame of exactly 512 bytes is eight full packets and a
zero-length packet: a 512-byte read completes when its buffer is full,
before the zero-length packet, and the next read then completes empty.
A read longer than any frame always ends on the short packet, so one
read is one frame. A host still ignores an empty read (a zero-length
packet left over from a resync, or from a host that read 512).

**USB IDs for a host** (`padii_proto::usb::IDENTITIES`): `(VID, PID, name,
has the vendor interface)` for each identity: `045E:028E` xinput,
`1209:0001` hid, `1209:0002` keyboard (these two have the vendor
interface), `0F0D:0092` switch, `1209:0003` learn, `1209:0004` config
(M4; its bulk interface is not the vendor interface of §8.11),
`057E:2009` switch-pro, `1209:0005` xinput-plus (M4, with the vendor
interface). A test
checks them against padii-identity's descriptors.

**Session, clients and safe retries** (`padii_proto::session`). Each
`Hello` starts a new **client** and returns a token of its own (never
0, never handed out twice in a USB session). Every token stays valid
until a bus reset, so waybar's `Hello` does not end the TUI's session,
and two programs never share a token. The pad keeps no token table: a
token is the client's number times an odd constant, XOR a random secret
made at the first `Hello`; the pad checks a token by undoing that and
comparing the number with the count of `Hello`s. A bus reset makes a new
secret. `Hello` and `Status` need no session (waybar sends one control
transfer); the other direct reads need a `Hello` first but no token; a
submitted request needs a token.

**The token is a guard, not authentication.** It keeps a stray host (a
program from before a bus reset, a second program that skipped
`Hello`) and a mix-up with a real pad (a borrowed VID:PID) from running
a request; anyone who can open the device can send `Hello` and get one.
Who may open the device is decided by the OS: on Linux, by the udev
rule's permissions on the usbfs node (§8.11).

**One host program.** The arbitration between programs is on the PC:
gamepadii's daemon owns the pad and orders the requests of the TUI, the
CLI and waybar (owner decision, 2026-10-26). A host should reach the pad
through that one program. Several hosts at once get only the minimum
safety below: no request done twice, no reply taken by the wrong
client, `300` or `306` instead of a wrong answer.

The pad works on one request at a time. `ReplyCache` keys a client's
last request by **its token, its seq and the CRC-32 of its whole
frame** (the header included), and keeps its reply, in one of
`session::CLIENTS` slots (2; a const generic, so a build can change it;
1 104 bytes of RAM with 512-byte replies, `REPLY_CACHE_BYTES`). The same
key again gets the cached reply (`Replay`) or, while the work runs,
`InWork` (Pending on EP0); another request while one is in work is
`Busy` (`300`, or a stalled OUT on EP0); anything else is a new request
(`Run`). Slots and replacement:

- A client's new request replaces its own last reply. A new client
  takes a free slot, or the least recently used one (a slot is used by
  a submit, a retry and the end of the work). **A slot with a request in
  work is never replaced**: with no other slot, the new client gets
  `300 Busy`. So the TUI submits, the CLI submits and collects, and the
  TUI still collects its own reply.
- **A replaced reply gets `306 ReplyEvicted`, not `103`.** The pad keeps
  a marker (token, seq) for each of the last `session::EVICTED` (4)
  clients whose reply it replaced, one per client. A `Collect` for that
  seq gets error `306` with the client's token and seq in the header,
  and a submit of the same token and seq gets `306` too and is **not
  done again** (`Admit::Evicted`: the firmware finishes it with the
  error). `306` means "the result is unknown: read `Status`
  (`config_gen`) and the section, do not resend blindly". `103` stays
  "no request with this seq" (never sent, or a marker that has gone).
  A host sends a `Collect` only after the pad took its Submit, so
  padii-client reports a `103` on a `Collect` as `306` (2026-11-02):
  with more than 6 clients at once, the marker can go.

Why this is safe:

- A run of a program that sends `SetProfile { 2 }` with seq 1 and exits,
  then a new run that sends `Hello` and the same message with seq 1:
  the new run has a new token, so its frame differs and the request
  runs again. It is never taken for a retry of the old run's.
- Identical token, seq and bytes can only come from one client (a token
  is never handed out twice), so replaying them is a true retry.
- **A reply's header has its request's token and seq.** EP0 `Collect`
  has the seq only (the setup packet has no room for a token), so the
  pad may send the reply of another client that used the same seq (it
  sends the most recently used slot's); a host takes a collected frame
  only when `Header::answers` its request. On another token's frame, it
  submits its request again (the same bytes: a retry, never done twice,
  which makes its slot the most recent) and collects again. So the TUI
  and the CLI at once never take each other's replies. A Pending frame
  has the token and seq too.
- `Seq` is a host's counter: a random start (from the caller; the crate
  has no random source), never 0, 65535 wraps to 1. A retry sends the
  same seq and bytes; a new request takes the next seq.

The firmware builds the reply frame with `ReplyCache::reply_header()`;
`finish` refuses a reply whose header is not the request in work's.

**Messages** (`padii_proto::msg`, `padii_proto::envelope`). A reply has the
ID of its request; `0` is `Error`.

| ID | Request (body fields) | Reply | Kind |
|---|---|---|---|
| 1 | `Hello { nonce }` | `HelloReply { magic, major, minor, nonce, token, capabilities, build_id, board_uid (8 bytes), board, board_name, model_id, model_hash, key_count, modes, slot_count, name_len, staging_len, led_preset_count }` | direct, no session |
| 2 | `Status {}` | `StatusReply { mode, profile, flags, uptime_ms, config_gen, profiles_gen, last_result, event_seq, unsaved_profiles, unsaved_presets, next_mode, default_mode, presets_gen, channel_gen }`; 8–13 optional | direct, no session |
| 3 | `ListProfiles { first }` | `ProfileList { entries: [{ slot, name, enabled, hash }], next }` | direct |
| 4 | `Events { since }` | `EventBatch { events: [{ seq, time_us, kind }], next, more }` | direct |
| 5 | `InputState {}` | `InputStateReply { keys, buttons, dpad, event_seq }`; 4–9 kept for the sticks and triggers, 10 for a key list | direct |
| 6 | `GetSection { section, offset }` | `SectionData { section, offset, total, bytes, crc, config_gen }` | submit |
| 7 | `Begin { expect_config_gen }` | `Done` | submit |
| 8 | `Put { section, offset, bytes }` | `Done { staged }` | submit |
| 9 | `Apply { len, crc }` | `Done { effect, ignored, config_gen, profiles_gen, hashes, game_hash, ignored_more }` | submit |
| 10 | `Save { force }` | `Done` | submit |
| 11 | `Revert {}` | `Done` | submit |
| 12 | `ClearProfile { slot }` | `Done` | submit |
| 13 | `SetProfileMeta { slot, name, enabled }` | `Done` | submit |
| 14 | `SetProfile { slot, persist }` | `Done` | submit |
| 15 | `ClearGameSlot {}` | `Done` | submit |
| 16 | `SetMode { mode, one_boot }` | `Done { effect: NeedsRestart }`, or `200` for learn mode with `one_boot` false | submit |
| 17 | `Restart { into }` | `Done { effect: Reenumerates }` | submit |
| 18 | `FactoryReset { confirm_token }` | `Done`, or error `305` with a token | submit |
| 19 | `ClearLedPreset { slot }` | `Done { config_gen }`, or `216` while a field names the slot | submit |
| 20 | `ListLedPresets { first }` | `LedPresetList { entries: [{ slot, name, hash }], next }` | direct |
| 21 | `ListChoices { kind, first }` | `ChoiceList { kind, total, entries, next }` (2026-10-29) | direct |

- **The Hello head.** `HelloHead { magic, major, minor, nonce }` decodes
  indexes 0–3 of a Hello reply of **any** major: every major keeps them
  at the same place with the same meaning. A host reads the head of a
  major-3 pad whose reply has required fields it does not know, and
  then tells the user which firmware it found (`HelloHead::from_frame`,
  `is_ours`). The CDDL has it as `hello-head-body`.
- **`SectionData.config_gen`** (index 5): the `config_gen` when the part
  was read. A host joins the parts with `SectionReader`: each part at
  the offset after the last, the same section, and the same `total`,
  `crc` and `config_gen` in each (`Changed` otherwise: the reader starts
  over from offset 0); then the CRC-32 of the whole. The section is in
  the caller's buffer (no allocator).
- **The LED presets** (M2 part H's open points, decided here):
  `ClearLedPreset { slot }` empties a slot (RAM; `Save` keeps it), like
  `ClearProfile`. `ListLedPresets { first }` is a direct read, paged like
  `ListProfiles`: the slots that hold a preset, `{ slot, name, hash }`,
  empty slots left out; the pad keeps the names and hashes in RAM (at
  boot and after each write). The hash is the CRC-32 of the preset's
  section bytes, the same as its `SectionData.crc`. `Hello` gives the
  slot count (`led_preset_count`, 16). Capability 13 covers the preset
  section, `ClearLedPreset` and `ListLedPresets`. Most bytes: 440 for 16
  entries with 16-byte names.
- **The pad describes its choices** (owner, 2026-10-29: "these effects
  can change in the future. so the protocol and fields must contemplate
  it"). `ListChoices { kind, first }` (message 21, EP0 `wIndex 0x7015`,
  `wValue` the kind and the first entry × 256) is a direct read: the
  choices of a kind, at most 8 a reply, paged with `next`. Kind 0 is
  the rumble effects, kind 1 the rumble colours (profile field 16);
  `kind` is an open code. Each entry has the `code` the field takes, a
  stable `key` (kebab-case, for a host's files), the `name` to show,
  and, by kind, `params` (what the effect uses), `colour` (its own
  colour) or `rgb`. A kind that the pad does not have gives `total` 0,
  not an error. Capability 14 (`Choices`) covers it. The USB side
  writes the reply with its small CBOR writer from padii-proto's
  `choices` tables (no minicbor on core 0); a host test checks that it
  is minicbor's bytes. PROTOCOL.md has the fields.
- **Hello: the firmware's limits** (2026-10-29): optional fields 18
  `unsaved_sections` (16, the most changed sections the RAM config
  holds unsaved) and 19 `staged_sections` (40, the most sections in one
  transaction), so a host does not hard-code them. An older pad leaves
  them out.
- **Hello: the pad's name** (owner, 2026-11-02): optional field 20
  `name`, the pad's effective name (§7.1, at most 40 bytes): the global
  `name`, or the default name (`Haute42 S16 9AB9`). gamepadii lists the
  pads by it; padii-client's `PadInfo::name` carries it. Core 1 encodes
  the Hello reply again when the global name changes
  (`channel::HelloName`, after each served request and each loop of
  the config service), so a rename (`Apply`, `Revert`, a factory reset)
  shows in the next `Hello` with no restart. An older pad leaves the
  field out; a host then makes the default name itself
  (`padii_config::pad_name::default_name`).
- **Hashes:** the host stores the pad's hash (a profile's, a preset's)
  and never computes it. A different hash means the content changed.
- **Status for syncing** (owner decisions B, C and D, 2026-10-28). New
  optional fields; a pad built before sends none, and a host then reads
  `None` and uses the `UNSAVED` bit alone. Nothing is renumbered.

  | Index or flag | Field | Meaning |
  |---|---|---|
  | flag 64 | `UNSAVED_GLOBAL` | the global section differs from the flash |
  | flag 128 | `UNSAVED_MODEL` | the model ID section waits for a save |
  | flag 256 | `ONE_BOOT` | a `SetMode { one_boot: true }` waits; `next_mode` is it |
  | 8 | `unsaved_profiles: u16` | bit *n*: profile slot *n* has unsaved changes (name, cycle flag or content; a cleared slot too) |
  | 9 | `unsaved_presets: u16` | bit *n*: LED preset slot *n* has unsaved changes |
  | 10 | `next_mode: input-mode` | the mode of a `Restart { Pad }` now: the one-boot mode, else the active profile's mode, else `default_mode` (no boot key) |
  | 11 | `default_mode: input-mode` | the global `default_mode` in RAM; never learn |
  | 12 | `presets_gen: u32` | goes up when a preset's slot, name or content changes, as `profiles_gen` does for the profiles |
  | 13 | `channel_gen: u32` | `config_gen` just after the last channel request that changed the config (any client's) |

  `UNSAVED` stays, with its meaning ("RAM differs from the flash"): it
  is set when any of the above is. "Unsaved" means "differs from the
  flash", so a change and its undo on the pad clear the bit. A
  `SetProfile` drops the active slot's changes only (bit `profile`);
  the other slots' changes stay in RAM until `Save` or `Revert`.

  How a host uses them: before a mode change, `unsaved_*` and the two
  flags say what a restart without `Save` would lose (the hand-off keeps
  the active profile and the globals only). After a lost reply, `Status`
  settles the state: `ONE_BOOT` and `next_mode` say if a `SetMode` was
  taken; `UNSAVED` and the bit sets say if a `Save` was; `config_gen`
  against the host's last `Done.config_gen` says if an `Apply` was.
  `config_gen > channel_gen` means the pad itself (the system layer, a
  hotkey, the menu) changed the config after the last channel change:
  read the sections again. `config_gen` keeps its meaning and can still
  jump by more than one.

  Size: the largest `StatusReply` is 137 bytes (145 with the header,
  since the variants of 2026-11-11; it was 68 and 76). One frame on
  both transports; on the vendor interface it is three 64-byte
  packets at most. A typical one (small
  counters) is about 40 bytes, one packet. On EP0 the host reads with
  `wLength` 512, as for every direct read.
- **Proposals for syncing, not built** (for the owner; decisions page):
  a per-section counter (`global_gen`, a counter per slot), so a host
  reads only the section that changed; a reason for the last
  `config_gen` change (the section and the source) in `Status` or in
  the `ConfigChanged` event; the active profile's content hash in
  `Status` (now in `ListProfiles` only); an event for "saved" and
  "reverted"; the unsaved bits in the `ConfigChanged` event, so a host
  on the vendor interface needs no `Status` poll.

- Sections (`SectionRef`, `[code]` or `[code, slot]`): 0 global,
  1 slot meta, 2 slot content, 3 game slot, 4 model data (read only),
  5 model ID, 6 a custom LED preset (`[6, n]`, n = 0–15; added in M2
  part H). The game screen's sections (2026-11-06, `Cap::GameScreen`,
  screen §6.8.8): `[0x40, n]` labels, `[0x50, n]` screen, `[0x60, n]`
  splash of slot n, and `[0x41]`, `[0x51]`, `[0x61]` of the game slot.
  A stored slot's go to the image region at `Apply` (configuration
  §7.2.1): outside `Save`, `Revert` and the unsaved marks. The slot
  must hold a profile after the `Apply` (else `212`). The game slot's
  stay in RAM and go with the game slot. An `Apply` with the game
  slot's profile (`[3]`) clears the game slot's three parts, except the
  parts in the same `Apply`: a new game does not show the old game's
  images (2026-11-06, with gamepadii). An `Apply` of image sections
  only keeps the other parts. `ProfileEntry` fields 4–6 and
  `Status` fields 14–16 give the CRC-32 of each part. The macros
  (2026-11-10, `Cap::Macros` = 21, configuration §7.1.1): `[0x70, n]`
  of slot n and `[0x71]` of the game slot. A slot's are a config
  section (unsaved until `Save`; `Revert` drops them); the game slot's
  stay in RAM, and a new game slot profile clears them unless the same
  `Apply` writes them. The slot must hold a profile after the `Apply`
  (else `212`). The pad keeps its own encoding of the record.
  `ProfileEntry` field 7 and `Status` field 17 give its CRC-32. With
  them, a `ListProfiles` reply holds at least 9 entries and sets
  `next`. `Status` field 18 (2026-11-10) is the storage use
  `[used, capacity, largest, image_slots]` (configuration §7.2.2):
  a host warns before a `Save` of a section longer than `largest`.
  The
  bytes of a config section are its padii-config record
  (§7.1). A `Put` or a `SectionData` carries at most 448 bytes. The
  largest profile measures 268 B and the largest LED preset 261 B, so
  one `Put` holds either. An empty preset slot reads with total 0.
- **The capture log** (2026-11-11, `Cap::Capture` = 22, in every
  build; configuration §7.2.3): `GetCapture { offset }` (29) reads the
  log on the flash in parts of at most 448 bytes, `CaptureData { total,
  offset, bytes }`; `total` 0 is no log, an `offset` past `total` is
  `210`. `ClearCapture {}` (30) erases it and the arm marker and
  answers `Done`. `ArmCapture {}` (31, `Cap::CaptureArm` = 23) writes
  the arm marker: the next plug-in records a capture; `CaptureData`
  field 3 `armed` shows it. Not a
  section: the log is up to 32 KB (a section's `offset` and `total`
  are `u16`, and its CRC would be computed over the whole log at each
  part), and it is not config. The log has its own CRC; the host
  checks it after the join (`capture::Capture::parse`).
- `Put` offsets are contiguous for each section. `Apply`'s CRC-32 covers
  every `Put`'s bytes in the order the pad took them.
- **Model data** (`ModelData`, section 4): the model's ID, name, source
  status, plate size, the key diameters, the Fn key (field 9, not set:
  none), and for each key its ID, board name, face, position, size, LED
  indexes, printed labels and key shape (field 8, not set: round; a pill
  has its length and angle). The firmware encodes it straight from
  padii-boards with `ModelView`, with no list in RAM. The S16's is 732
  bytes (two parts). `model_hash` in `Hello` is its CRC-32.
- Events (`EventKind`, `[code]` or `[code, arg]`): 0 input edge
  `{ key, down, action (the logical result, a padii-config key action),
  queued_us }`, 1 profile changed (slot), 2 mode changed, 3 system layer
  (open), 4 config changed (`config_gen`), 5 game slot set, 6 game slot
  cleared, 7 restart pending. At most 16 in a batch; an unknown kind
  decodes as "not set" and keeps its seq. The pad pushes the same
  `EventBatch` on the vendor interface with flag 4.
- `InputStateReply`: `buttons` bit *n* is padii-config's `Button` code
  *n* (0 `south` … 13 `misc1`, 14 `c`, 15 `gripl`, 16 `gripr`); `dpad`
  bit *n* is `Direction` *n* (0 up, 1 down, 2 left, 3 right).
- `Done.ignored`: what a write holds that this firmware does not know,
  the first 8 (`padii_proto::ignored`): an unknown field index
  (`profile[3].#9`); a key-map entry whose value is an unknown code,
  which the decode drops so the key keeps its default
  (`profile[3].map[18]`, the key ID as in a validation error; also
  `shift`, `global.quick`, `global.boot_keys`); a field whose enum code
  is unknown and decodes as "not set" (`profile[3].socd`, `fn_tap`,
  `leds`, `led_effect`, `led_colours`, `rumble_leds`, `global.sidebar`,
  `default_mode`, `leds`, `led_fallback`, `led_effect`, `led_colours`,
  `effect_fallback`, `colours_fallback`, `led_preset[n].effect`). `Done.ignored_more` (index 7, `true`) says
  that more than 8 were found and the rest are not listed; not set
  means none more (`ignored::Ignored { paths, more }`,
  `Done::set_ignored`).
- **Capabilities** (`Cap`, a sorted CBOR array, not tag 258, at most
  64): 0 EP0 channel, 1 vendor interface, 2 event push, 3 reads
  (`Status` to `GetSection`), 4 transactions, 5 slots (`ClearProfile`,
  `SetProfileMeta`, `SetProfile`), 6 game slot, 7 `SetMode`, 8 `Restart`
  to the pad, 9 to BOOTSEL, 10 to the config identity (M4), 11
  `FactoryReset`, 12 model data, 13 the LED presets.
- Decisions made while building: `Pending` is a header flag, not a
  message. `SetProfile { persist }` also sets `default_profile` in RAM,
  and `Save` keeps it (no flash write as a side effect). `Save { force }`
  takes the confirm token from the `302` error, and `FactoryReset` takes
  the one from `305`. The game slot has **no name**. It would need a
  section that padii-config does not have (`Slot::Game.meta()` is
  `None`), and the host that wrote the slot knows its name. If the OLED
  should show it, a `GameSlotMeta` section is a new section code later.
- The largest messages: `SectionData` 480 B, `ProfileList` with 16 full
  entries 472 B, `Put` 464 B, `Done` 465 B, `EventBatch` with 16 input
  edges 459 B, `LedPresetList` 440 B, `HelloReply` 326 B, `StatusReply`
  68 B. All are under
  the 504 bytes after the header (`tests/sizes.rs`).
- **Re-exports for a host:** `padii_proto::padii_config`, `crc32`, and the
  code enums that messages carry (`InputMode`, `Button`, `Direction`,
  `KeyAction`, `LedEffect`, `EffectSpeed`, `ColourSet`, `LedColours`,
  `Rgb`; round 18 removed `LedRef` and `LedSetting`). `Error`,
  `FrameError` and `ReadError` implement `core::error::Error`.

**Errors** (`padii_proto::error`): `Error { code, text, path,
confirm_token }`. The text is at most 48 bytes and the path at most 32.
A code is never reused. A host that does not know a code uses its
group: 1xx transport and framing, 2xx validation, 3xx state, 4xx
storage, 5xx capability (what this build, identity or transport cannot
do). 104 and 108 moved to 5xx before the first release and stay unused.

| Code | Name | When |
|---|---|---|
| 100 | `BadFrame` | shorter than the header, not `[id, body]`, bytes after it |
| 101 | `NoSession` | a request before `Hello` |
| 102 | `BadToken` | not the session's token |
| 103 | `UnknownSeq` | `Collect` for a seq with no request (never sent, or its `306` marker has gone) |
| 105 | `UnknownMessage` | an unknown message ID |
| 106 | `UnknownFlags` | an unknown header flag |
| 107 | `BadMessage` | the body does not decode |
| 109 | `BadSeq` | seq 0 in a submitted request |
| 200 | `Invalid` | not valid; the text says why. Also learn mode as a mode at plug-in (padii-config `ErrorKind::LearnAtPlugIn`; path `global.default_mode` or `profile[n].mode`) |
| 201 | `KeyNotOnModel` | padii-config `ErrorKind::KeyNotOnModel` |
| 202 | `KeySetTwice` | `ErrorKind::KeySetTwice` |
| 203 | `OutOfRange` | `ErrorKind::OutOfRange`; the text has the range |
| 204 | `TooLong` | `ErrorKind::TooLong` (a name over 16 bytes) |
| 205 | `TooMany` | `ErrorKind::TooMany` |
| 206 | `UnknownModel` | `ErrorKind::UnknownModel` |
| 207 | `UnknownCode` | an enum code the firmware needs but does not know (`SetMode`) |
| 208 | `BadCrc` | `Apply`: CRC-32 mismatch |
| 209 | `BadLength` | `Apply`: length mismatch, or a section over its maximum |
| 210 | `BadOffset` | `Put` not contiguous, `GetSection` past the end |
| 211 | `BadSection` | a section this request cannot use (a `Put` of the model data) |
| 212 | `BadSlot` | a slot out of range |
| 213 | `BadRecord` | staged bytes that do not decode as the section's record |
| 214 | `StagingFull` | over Hello's `staging_len` |
| 215 | `BootselLockout` | kept: a write that would lock out BOOTSEL (§6.7) |
| 216 | `NoPreset` | `Apply`: an LED setting names a custom preset slot with no preset; `ClearLedPreset` of a slot that a field names (M2 part H) |
| 300 | `Busy` | another request is in work |
| 301 | `ConfigChanged` | `Begin`: `config_gen` is not the expected one |
| 302 | `NewerConfig` | `Save` over a newer firmware's record; has a confirm token |
| 303 | `NeedsRestart` | not possible until a restart |
| 304 | `NoTransaction` | `Put` or `Apply` with no `Begin` |
| 305 | `ConfirmNeeded` | `FactoryReset` without the right token; has a new one |
| 306 | `ReplyEvicted` | `Collect` (or a submit again) of a request whose reply was replaced in the cache: the result is unknown; read `Status` and the section, do not resend blindly |
| 400 | `StorageFull` | no room in the config storage |
| 401 | `WriteFailed` | a flash write or erase failed |
| 402 | `ReadFailed` | a stored record could not be read |
| 500 | `NotSupported` | a message whose capability is absent (in this build, identity or transport) |
| 501 | `TooLarge` | a frame over 512 bytes, or a reply over the reply cache |

**For the firmware side (`pad-rp/src/channel/`): the LED preset check
(216).** `Apply` validates the config as it would be after the
transaction: the staged sections over the live ones. Every preset
slot that an effect or colours field names (a profile's `led_effect`
and `led_colours`, the game slot's, the global ones and the global
fallbacks; an old field reads into these, configuration §7.1) must
hold a preset, counting a preset staged in the same transaction
(padii-config's `check_presets`). Otherwise `Apply` fails with `216` and
the path of the first such field (`profile[1].led_colours`), and
changes nothing. `ClearLedPreset` refuses the same way while any field
names the slot, so no request reaches a state that `Apply` would refuse.
The global fallbacks cover only a preset that is gone for another
reason (a flash record that could not be read).

**The spec and the fixtures.** `crates/padii-proto/padii-proto.cddl`
(RFC 8610) has every message, body, field index and code.
`crates/padii-proto/tests/fixtures/` has the golden bytes (68 files). There are 60
messages, at least one request and one reply for each ID
(`NN-name.req.cbor`, `NN-name.rep.cbor`), the S16's model data and its
hash, four whole frames, and the EP0 setup packets. A deliberate change
rewrites them with `PAD_PROTO_BLESS=1 cargo test -p padii-proto --test
golden`, the same mechanism as padii-config. The `cddl` crate (0.10.7, a
dev-dependency) validates every fixture against the CDDL in the tests.
The tests also check that the CDDL has a rule for each Rust message type
(an exhaustive match: a new message does not build without one). The
evolution tests check that an unknown field is skipped, a missing
optional field is `None`, an unknown code or event kind is "not set",
and that each golden reply still decodes with a new field added.

#### As built (M2 part C, firmware, `pad-rp`, 2026-10-26)

Built on host tests and the virtual pad only. The S16 is lent, so no
round has tried it yet ([m2-plan](../m2-plan.md#part-c-the-control-channel-done),
the hardware checklist).

**Where the code is.** All of it is pure except `link.rs` and the USB
glue, and the host tests include the same files:

| File | Core | What |
|---|---|---|
| `pad-rp/src/front.rs` | both, under one lock | the USB side: two inboxes (EP0, vendor), the session and its reply cache, the published `Hello` reply, `Status`, the profile and LED preset lists, the event ring, the vendor outbox |
| `pad-rp/src/channel/` | 1 | the work (`serve.rs`, `hello.rs`, `events.rs`, the rest in `mod.rs`): `serve` takes a request, `Service::handle` does it on the RAM config, the reply goes into the cache; the slot index, the overlay, the transaction, the game slot, the tokens; `publish`, the config events (`Watch`), the input events (`Actions`) |
| `pad-rp/src/link.rs` | 0 and 1 | the shared `Front` (a `CriticalSectionRawMutex`, one RP2040 spinlock), the vendor endpoint tasks, the input edge queue, core 0's flash as core 1's `Storage` |
| `pad-rp/src/usb.rs` | 0 | the BOS capability, the MS OS 2.0 set on `0x71`, the channel's vendor requests on EP0 |
| `pad-rp/src/config_service.rs` | 1 | runs `serve` after the layer's keys (`serve` publishes before each reply), then publishes again after the wake; carries out a restart after the reply has gone |

**Non-blocking.** The USB handler (EP0) and the two endpoint tasks only
copy: a frame into an inbox, a reply or a published read out of the
`Front`. Each holds the lock for one copy (at most 512 bytes for an EP0
read, 576 for an IN frame); no decode, encode or CRC runs under it. A
direct read (`Status`, `ListProfiles`, `ListLedPresets`, `Events`,
`InputState`, `Hello`) is answered on core 0 from what core 1 published
last, with the front's own small CBOR writer (`front::Cbor`, the same
bytes as minicbor's; a test checks each). Everything else waits in an
inbox: `Submit` takes it and wakes the config service, which decodes,
validates, encodes and computes the CRCs on core 1, between its other
work. Flash goes through core 0's storage task, one step per input pass
(part B), so a save never stops the input for more than one flash step.
The input pass gains one compare per pass (the debounced pins against
the last pass's) and, only on a pass where they changed, a 20-byte copy
into the edge queue; core 1 names the keys and their actions and
encodes the events. A press of a shift key with a system action sets a
bit for core 1, nothing more.

**The rules as built** (the design's, with what the code chose):

- **One request in work at a time.** Core 1 serves the inboxes one after
  the other, so `300 Busy` comes only from the EP0 inbox: a `Submit`
  while another EP0 request waits or is in work stalls, and `Status`'s
  `last_result` says 300. The same frame again is a retry: taken, and it
  changes nothing. The vendor OUT task reads no packet while its inbox
  is full, so the host's next write waits (NAK).
- **The reply cache** is padii-proto's (2 clients, `306` for an evicted
  reply). `Collect` for the seq in the EP0 inbox answers `Pending`
  before it looks in the cache, from the `Submit` until core 1 puts the
  reply in the cache (also while core 1 has taken the request and not
  admitted it yet). The vendor interface's direct reads and
  its `Hello` are answered at once and not cached.
- **A read after a reply shows the request** (2026-11-10). A direct
  read that the host sends after it has a request's reply shows that
  request's change: `Status` (the flags, the unsaved sections, the
  generations, the game slot's hashes in fields 14 to 17, the storage
  use in field 18), `ListProfiles`, `ListLedPresets` and `Hello`'s
  name. Core 0 answers a direct read at any time, so `serve` publishes
  the data of the direct reads before it puts the reply in the cache
  or the outbox. Before, the config service published after the
  reply: a `Status` read at once showed the state before the write
  (S16: `padctl game clear` read the game slot flag back as on). The
  storage use is current too: core 0's storage task writes it before
  it wakes core 1 with the result of a flash step. A host needs no
  wait and no second read.
- **The vendor outbox holds one frame.** The IN task sends it, then the
  event batches (after a `Hello` on that interface). If a host does not
  read the IN endpoint and sends a second request, the first reply is
  replaced; the host's retry gets it from the cache.
- **Writes.** The globals and the active profile are the RAM config, as
  for the system layer; `Save` writes them. A write to another slot, its
  name or an LED preset goes into an **overlay** in RAM (up to 16
  sections) until `Save` writes it or `Revert` drops it; a switch to
  such a slot reads the overlay. The pad's save key saves the overlay
  too, and the unsaved mark counts it. `Revert` reads the globals and
  the active slot from the flash again (3 loads) and refreshes the slot
  index only for the slots and LED presets the overlay held (round 16b:
  rebuilding the whole index, as the boot does, took longer than
  padctl's 10 s wait on a well-used store, since each key the store
  lacks is a scan of the whole map).
- **`Apply`** checks the length and the CRC-32, then decodes, resolves
  and validates every staged section (padii-config's checks, the LED
  presets with padii-config's `check_presets`, `216`) before it changes
  anything. `Done.ignored` and `ignored_more` come from
  `padii_proto::ignored`. The staging buffer is 4096 bytes (Hello's
  `staging_len`), at most 40 sections.
- **Tokens:** `302` (`Save` over a newer record), `307` (a host's
  `SetProfile` over unsaved changes) and `305` (`FactoryReset`) each
  refuse with a fresh random token; the same request with it does it.
  The pad never asks on the OLED for a host; it only shows what a
  host's request changed, as a 1.5 s banner (`PC` / `saved`, ...;
  2026-10-27, configuration §7.4 "As built (round 16)"). An `Apply` of
  image sections only shows no banner (2026-11-06, screen §6.8.8).
- **`ClearProfile`** of the active slot refuses (`200`, "active profile:
  switch first"). **`SetProfile`** to an empty slot is `212`.
  `persist` also sets `default_profile` in RAM.
- **The game slot** runs in RAM only, and `Save` never writes it. A
  profile switch, `Revert`, `ClearGameSlot`, a change from the pad's
  keys, BOOTSEL, a factory reset, or a power cut or plug-out clears it.
  A restart in another mode (the menu, `Restart { Pad }`) keeps it,
  active as before (2026-10-29, configuration §7.4 "As built
  (2026-10-29): the game slot through a restart"). After that restart
  it stops only if an LED preset that it names is gone. Its `mode`
  field restarts nothing.
- **`SetMode { one_boot }`**: without `one_boot` it sets the global
  default mode in RAM; with it, the next boot only. Either replies with
  the restart pending; **`Restart { into }`** to the pad restarts through
  part E's hand-off (the RAM config's unsaved parts and the game slot
  survive; the overlay does not), to BOOTSEL as the menu does. `ConfigIdentity` is `500`
  until M4. **`FactoryReset`** formats the storage and reboots with no
  hand-off. The restart waits until the reply has reached the host (the
  host collected it, or the IN endpoint sent it) or 100 ms, then for the
  flash to be idle.
- **Events:** a ring of 64 encoded events (32 bytes each). Input edges
  carry the key ID, up or down, the logical action (the profile's map,
  or the shift layer's or the game slot's), and the time of the pass.
  An up edge names the action of its down edge (owner, 2026-11-02): a
  key latched over a profile change (§6.4) names the action that the
  report releases, not the new profile's. An up edge of a key that the
  last pass did not map (a layer opened while it was held) names none.
  **`queued_us`** (owner, 2026-11-02) is how long the edge waited in the
  pad: from the time of the core 0 pass that saw the edge (the clock is
  read at the start of the pass, before the pins; it is the event's
  `time_us`) to the time core 1 takes the edge from the queue, just
  before it encodes its events. Both clocks are the same 1 MHz timer.
  It does not include the scan (up to 1 ms before the pass) nor the
  USB poll after it. 65535 means 65.535 ms or more. Core 0 adds no work
  for it: the pass time is already in the edge.
  **The order of the events** (2026-11-03, M6 round 3): an input
  event's time is its core 0 pass, but a config event's time is when
  core 1 pushes it. Before, the Fn press could come after the
  `SystemLayer` it caused, with an earlier time. Now the config service
  takes the queued edges before it pushes its events, and `time_us`
  never goes back in `seq` order: an edge that comes in the short gap
  after that gets the time of the event before it (`Front::event_stamp`).
  Only a time at most 1 s back is held: after a quiet period longer
  than half the 32-bit wrap (about 36 minutes), a new time looks
  "before" the last one, and it must keep its own time (gamepadii W2,
  2026-11-06).
  Profile, mode, system layer, `config_gen`, game slot and restart
  pending events come from a diff after each wake of the config service.
  `Events { since }` on EP0 reads the ring; the vendor interface gets
  them pushed. Edges dropped while core 1 is behind are counted, not
  queued (32 edges of queue).
- **`Hello`**: `build_id` is the git hash (`+` when the tree had
  changes), `board_uid` the flash chip's unique ID (zeros on the RP2350,
  whose flash driver has no read for it).

**The shift layer's system actions** (padii-config codes 4–10, in the
CDDL): SOCD cycle, D-pad mode cycle, brightness up and down, LED effect
cycle, profile next and previous. Core 0 passes the press; core 1 runs
it on the RAM config, as the system layer's quick functions do (the
change is unsaved; a profile switch over unsaved changes shows "Unsaved
changes, save first" and does not switch).

**Descriptors** (`padii-identity`): the HID and keyboard identities have
two interfaces (the vendor one is 1, on EP `0x87`/`0x07`), bcdUSB
`0x0210`, a BOS with the MS OS 2.0 platform capability, and a
descriptor set with a function subset for interface 1: the `WINUSB`
compatible ID and the device interface GUID
`{322E3D9D-9982-41F8-9303-AB4256016C2F}`. The `no-channel-interface`
feature builds them without it (`pad-rp-rp2040-m1-no-channel.uf2`): the
channel then runs on EP0 only. The XInput, Switch and learn identities
have neither; XInput and the Switch keep the channel on EP0.

*Changed 2026-10-27:* XInput first had the vendor interface as a fifth
(bcdUSB 2.10, and a set with the CCGP device feature, as the device
class is `0xFF`). Windows refused it (§8.11, "Windows result"), so
XInput is the capture's four interfaces again, byte for byte, and the
CCGP feature is gone from `padii-identity`. Its serial number string is
now the passive mark `PADP` (`padii_proto::usb::SERIAL_MARK`) instead of
the capture's `035362E`; `iSerialNumber`, bcdDevice, VID:PID and the
other strings are the capture's.

**Sizes** (RP2040, release, default build, `arm-none-eabi-size`, against
part G): flash 171 272 → 261 192 bytes (+89 920: padii-proto's messages and
their minicbor code about 20 KB, the work in `channel/` about 25 KB,
padii-config's encoders the firmware did not have yet, the front); static
RAM 30 744 → 60 176 bytes (+29 432: the config service's task now holds
the channel's service, its 4 KB staging buffer, the overlay and the
2 KB reply buffer, about 20 KB; the `Front` 6.9 KB; the vendor tasks).

**Tests.** `pad-rp/host-tests/tests/channel.rs` (30 tests): the direct
reads against minicbor's bytes, the model data in parts, retries,
`Busy`, header checks, eviction, transactions (good, bad CRC, stale
`Begin`), the LED preset check, `ignored`, `302`, `307`, the factory
reset, `SetMode` and `Restart`, the game slot, `Revert` (its loads,
Pending while it works), the vendor interface and its pushed events,
the ring, the input edges, the config events, the profile cycle. `modes.rs` checks where the vendor interface
is and that its descriptors fit the buffers. The virtual pad runs the
same code (below, and `tools/vpad/README.md`).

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
- **Windows result (2026-10-27): rejected.** xusb22 matches 045e:028e
  itself, took the whole device despite the MS OS 2.0 CCGP feature, and
  failed (Code 10, no `MI_00` hardware ID). So XInput has the four
  interfaces of a real 360 pad and **the channel on EP0 only**, as in
  the Switch identity: on Linux padctl and gamepadii use EP0 (no pushed
  events in XInput); on Windows the channel needs HID mode, or the
  planned XInput++ mode (M4: our own IDs, a composite device, xusb22 on
  interface 0 through the `XUSB10` compatible ID, WinUSB on the
  channel's interface; [decisions](../decisions.md)).

**The setup packet is our own**, not the fork's `0x47` / `0x50nn`.
One HELLO that finds both firmwares was the only reason to keep it.
gamepadii probes the new firmware first and the fork second; an unknown
vendor request stalls at once, so the second probe costs about 1 ms.
The values are fixed in `padii-proto`, next to the MS OS 2.0 vendor code
(they must differ).

**Notes from gamepadii's review (2026-10-26):**

- The vendor interface uses a subclass and a protocol that no driver
  matches: not `0x5D` (xpad's Xbox 360 match, protocols `0x01`, `0x03`,
  `0x81`) and not `0x47` (the Xbox One path, with `0xD0`). The values
  are in `padii-proto`, and a vpad test checks that xpad binds only its
  own interfaces with the fifth one present.
- gamepadii probes only devices that are candidates by VID:PID (our test
  PIDs `1209:0001`–`0004`, the borrowed IDs, the fork's). On shared or
  borrowed IDs the match stays "likely" until `Hello` confirms it.
- **A passive signature, before any vendor request.** VID:PID never
  proves the pad (XInput and the console identities borrow real IDs).
  In HID and keyboard gamepadii reads sysfs: the vendor interface's
  class, subclass, protocol and its interface string (a fixed text in
  `padii-proto`). In XInput (no vendor interface since 2026-10-27) it
  reads the device's serial number: it starts with `PADP`
  (`padii_proto::usb::SERIAL_MARK`, the `Hello` magic), where a real 360
  pad has its own serial. Then it sends `Hello` only to confirm and to
  read the version. A real Xbox 360 pad never gets a vendor request. In
  the Switch identity (no vendor interface) gamepadii sends one EP0
  `Hello`; the same serial mark is a second passive hint if the console
  accepts it (to test on the Switch 1 and 2).
- The udev rule for the new interface is gamepadii's (usbfs is per
  device, so the rule shape stays; it adds the test PIDs). The owner
  installs it.

**Arbitration is on the PC** (owner, 2026-10-26). A gamepadii daemon
owns the pad: it claims the vendor interface once, passes the pushed
events to every program that listens (the TUI, `status --follow`,
scripts), and sends requests to the pad one at a time (gamepadii #92).
The pad keeps only the minimum safety for hosts without the daemon (a
flash tool, a WebUSB page, Windows, the CLI alone): the token, the safe
retry, `Header::answers`, a reply cache of 2 slots, and 306
ReplyEvicted.

**As built (firmware, 2026-10-26).** As designed: the vendor interface
in the three PC identities, EP0 in every identity but learn, events
pushed on the IN endpoint after a `Hello` on the interface. Details in
§8.10, "As built (M2 part C, firmware)". The virtual pad serves the
same descriptors and runs the firmware's channel code
(`tools/vpad/src/channel.rs`); its tests `channel_xinput` and
`channel_hid` check that xpad and usbhid bind only their own interfaces
with the vendor one present, and talk to it through usbfs (BOS, the MS
OS 2.0 set, `Hello` and `Status` on EP0, then on the interface `Hello`,
`GetSection(Model)`, `Begin`/`Put`/`Apply`/`Save`). Not yet tried on
real hosts: Windows with the five-interface XInput identity (xusb22 on
interface 0, WinUSB on 4 through the CCGP subset) is the first item of
the next hardware round. *Later (2026-10-27):* Windows refused it (above);
XInput is four interfaces with the channel on EP0 and the serial mark,
and `channel_xinput` now checks that (four interfaces, xpad on
interface 0, the serial, `Hello`, `Status` and `ListProfiles` on EP0).
*Later (2026-11-03):* vpad also runs the firmware's input pass and
config service on the pad's own keys (`key-fn+key-s2`, `tools/vpad/src/pad.rs`): the Fn key's
layers, the quick functions and the shift layer change its RAM config,
and it pushes the same events as the pad (the key edges, then
`SystemLayer`, `ConfigChanged` and the others). A host can test its
reaction to a change made on the pad with no hardware.

**A host's restart, step by step (padctl, 2026-10-27).** What the
first host on EP0 (`tools/padctl`) does, from the code above; it was
not spelled out in one place:

1. Only on a candidate: our VID:PID, and in a PC identity the vendor
   interface in sysfs (class `FF`, subclass `70`, the interface
   string). A `045E:028E` without it (a real pad, the fork) gets no
   request at all.
2. `Hello` (IN, `wIndex 0x7001`, `wValue` a random nonce, `wLength`
   512): check the magic `PADP` on the head first, then the major, then
   the nonce. A stall is "not this firmware". `300 Busy` (the first
   moments after boot) means ask again.
3. Check the capability (`9` for BOOTSEL, `8` for the pad).
4. Submit (OUT, `wIndex 0x7020`, `wLength` the frame length) of
   `[token, seq, 0]` + `[17, {0: into}]`, seq from `Seq::new(random)`.
   A stall means refused: `Status.last_result` says why; `300` means
   ask again. `last_result` is one value for all hosts: another host's
   request can end between the stall and the `Status` read. A code that
   a stalled Submit cannot have (a code other than `100`, `101`, `102`,
   `109`, `300` and `501`, for example `0`) is that case: ask again.
5. Collect (IN, `wIndex 0x7021`, `wValue` the seq, `wLength` 512) until
   the frame is not Pending and `Header::answers` the request; another
   client's frame means submit the same bytes again. With `wLength`
   equal to the 512-byte cap, a full frame needs no zero-length packet.
6. The pad restarts once the reply has been collected (or after
   100 ms), so a Collect that fails right after the Submit is not an
   error: the host looks for the new device (`2E8A:0003`).

**`Restart` takes no confirm token.** Only `Save { force }` (302),
`SetProfile` over unsaved changes (307) and `FactoryReset` (305) have
one; `Restart { into: Bootsel }` needs only the session token from
`Hello`. A host that wants a "are you sure" asks its own user.

**A host's write of one global setting (padctl, 2026-10-27).** `padctl
set global FIELD=VALUE` (`tools/padctl/README.md`) does the §8.10
transaction on EP0, each request a Submit and Collect as above:
`GetSection(Global)` in parts (`SectionReader`), the edit on the record
read (`default` clears the field to `None`, so the pad's `resolve`
gives the firmware default and the sparse save drops it), padii-config's
`resolve` on the host before anything is sent, `Begin {
expect_config_gen }` with the `config_gen` of the read, the `Put`s in
`CHUNK_LEN` parts, `Apply { len, crc }`, `Save` (on `302`, with the
confirm token only when the user passed `--force`), and the read back.
The pad sends the full record, so "set or default" in `get global` is
the host's comparison with the model's factory globals: the fields the
sparse record would keep.

**A profile's LED fields and the custom presets (padctl,
2026-10-28).** `padctl set profile N` does the same transaction on
`Profile(N)`: the full record read, the edit (`led_effect`, `led_colours`, `rumble_leds`),
`ProfileRecord::resolve`, one `Apply`, the `Save`. An empty slot
(total 0) is refused before the write. `padctl preset put N` does it
on `LedPreset(N)`; an empty slot starts from a record with no fields.
`preset list` is the direct read `ListLedPresets` (`wIndex 0x7014`).
`preset clear N` sends `ClearLedPreset`, then `Save`. The pad checks
the preset slots on `Apply` and on `ClearLedPreset` (`216 NoPreset`,
with the path of the field that names the slot); padctl shows that
path and what to change.

#### As built (the host client, `crates/padii-client`, 2026-10-29)

The EP0 flow above (the restart, the write of a section, the preset
requests) and the probe policy are in `crates/padii-client`, the host
client. padctl and gamepadii use the same code. padctl keeps only
sysfs, usbfs, its command line and its text.

- **`Ep0`**: the transport trait. `control_in` and `control_out` are
  blocking and return `TransportError` (`Stall`, `Timeout`,
  `Disconnected`, `Other`). The host maps its USB layer's errors to it.
  padctl's usbfs maps `EPIPE` to `Stall`, `ETIMEDOUT` to `Timeout` and
  `ENODEV` to `Disconnected`. nusb has its own stall error. Each rule
  that depends on a stall uses `TransportError::Stall`: a stalled
  `Hello` is "not this firmware", and a stalled Submit makes the client
  read `Status.last_result`.
- **`Client`**: `hello`, `status`, `restart`, `call` (Submit, then
  Collect until the frame is not Pending and `Header::answers` the
  request), `get_section`, `write`, `save`, `revert`, `set_mode`,
  `list_led_presets`, `clear_led_preset`. A `Send` transport makes a
  `Send` client, so a GUI can run it on a worker thread. There is no
  async runtime.
- **`ClientError`**: each kind is a variant (`NotOurs`, `OtherMajor`,
  `Refused`, `NoCap`, `Protocol`, `Transport`), with a stable name from
  `kind()`. `NotOurs` and `Protocol` hold enums too, not text, so
  gamepadii can report an error as JSON.
- **`verdict(identity, has_vendor_interface, serial)`**: the probe
  policy as a pure function. The rules, in order: learn, never; the
  vendor interface shown, `Signature`; XInput with the serial mark,
  `SerialMark`; XInput without it, leave it alone; an identity that has
  the vendor interface but shows none, leave it alone; anything else,
  `Probe`. `Identity` is the crate's enum of the rows of
  `usb::IDENTITIES`. padctl reads the inputs in sysfs; gamepadii reads
  them from the nusb descriptors.
- **The events (planned).** The frames that the pad pushes on the
  interrupt endpoint (§8.5) get a second trait next to `Ep0`, with the
  same `TransportError`. The crate doc has its draft; it is not built.

### 8.12 Config backup and restore (M4 part D, 2026-11-03)

A **config backup** is a file with every config section that the
channel reads and writes. It is not a flash backup: `mise run
pad:backup` copies the whole flash with picotool in BOOTSEL, and
`pad:restore` writes it back with no check. A config backup goes over
the channel while the pad runs, and the restore goes through the pad's
own checks. The logic is in padii-client (`backup.rs`, `restore.rs`), so
padctl (`padctl backup FILE`, `padctl restore FILE`) and gamepadii use
the same calls. No protocol change: the existing requests are enough.

**What the file holds.** The sections as `GetSection` gives them (the
full records, not the sparse ones in the flash):

| Section | In the backup |
|---|---|
| `[0]` global | yes |
| `[1, n]` a slot's name and cycle flag | each slot that `ListProfiles` lists (slot 0 always) |
| `[2, n]` a slot's content | the same slots |
| `[6, n]` a custom LED preset | each slot that `ListLedPresets` lists |
| `[0x40, n]`, `[0x50, n]`, `[0x60, n]` a slot's game screen | each listed slot's parts that are set (format 2, 2026-11-06) |
| `[3]` the game slot | no: RAM only, a plug-out clears it |
| `[0x41]`, `[0x51]`, `[0x61]` the game slot's game screen | no: RAM only |
| `[0x70, n]` a slot's macros | each listed slot's macros, when it has some (format 3, 2026-11-10; a pad with `Cap::Macros`) |
| `[0x71]` the game slot's macros | no: RAM only |
| `[4]` the model data | no: read only, part of the firmware build |
| `[5]` the model ID | no: fixed by the build (a write of another model is `303`). The file records the model ID in its header |

Not in the file either: the runtime state (the active slot, the mode
of this boot, a one-boot mode, the unsaved marks, the events), the
crash record, and the firmware. The active slot at the next boot comes
from the global `default_profile`, which is in the file.

**The file** (format 1, format 2 when it holds image sections, format
3 when it holds the macros; the spec is
`crates/padii-client/config-backup.cddl`, the golden fixtures
`crates/padii-client/tests/fixtures/config-backup-v1.cbor` and
`config-backup-v3.cbor`):
a CBOR map with `0` the magic `"PADP config"`, `1` the format, `2` the
board, `3` the model ID, `4` the model data's CRC-32, `5` the firmware
build (information only), `6` the config hash, and `7` the sections
(`{0: section-ref, 1: bstr}`, by code, then by slot). **The config
hash** is the CRC-32 of the preferred CBOR encoding of field 7. A
reader encodes the sections again to check it, so a damaged file is
refused before anything goes to the pad.

**The formats.** A pad with `Cap::Macros` gives format 3. A format 3
file holds the macros of every slot that it holds: a slot with no
`[0x70, n]` has no macros. A file of format 1 or 2 has no `[0x70, n]`
and says nothing about the macros. A pad with no `Cap::Macros` (an
older firmware) gives format 1 or 2, as before: it cannot say what the
macros are. A reader refuses a `[0x70, n]` in a file of format 1 or 2.
An older reader refuses format 3 (`format 3; this tool reads formats 1
to 2`): it cannot write the macros back.

**The restore** (`Client::restore`):

1. The model: the board and the model ID must be the pad's. Another
   model is refused unless the host allows it (`--other-model`); then
   the pad's checks still refuse a section that does not fit the model
   (`201` and the others). A different model data hash is a warning
   only.
2. The pad must have no unsaved changes (else "save or revert first").
   So "unsaved" means "differs from the flash copy" during the whole
   restore.
3. If the active slot is not in the backup, the restore switches to
   slot 0 (`SetProfile`, not persisted) so that it can clear the slot.
4. A plan puts the work in **batches**. A batch is one transaction
   (`Begin`, `Put`s, one `Apply`) within `staged_sections` (40) and
   `staging_len` (4096 bytes), then the clears (`ClearProfile`,
   `ClearLedPreset`) of the slots that the backup does not have. All
   the sections of a batch must fit the RAM that holds unsaved sections
   of other slots (`unsaved_sections`, 16; the global section and the
   active slot do not use it). The order: the presets, the global
   section, the slots, then the clears. The global section goes in the
   one `Apply` of its batch, as every other write (CLAUDE.md: one
   `edit_global` per change).
5. Each batch: its transaction, its clears, a read-back, then `Save`.
   Before the last `Save`, the read-back is of the whole config: its
   config hash must be the file's (without the image sections). A
   failure before a `Save` sends `Revert`.
6. The macros (format 3, 2026-11-10) are config sections, so they go
   in the batches, before the `Save`. Each slot of the file whose
   macros hash on the pad (`ListProfiles`) is not the file's gets the
   file's `[0x70, n]` after its profile (the same transaction when it
   fits). A slot that the file holds with no macros gets an empty
   section: the pad removes its macros. A slot that the file does not
   hold loses its macros with its `ClearProfile`. Each macros write
   costs one unsaved section, the active slot's too; a clear of a slot
   with macros costs three. A format 1 or 2 file writes no macros: the
   slots that it writes keep the pad's macros, the read-back leaves the
   macros out, and padctl prints a note (`Restored::macros_left`). A
   file with macros on a pad with no `Cap::Macros` is refused before
   anything is sent (`RestoreError::NoMacros`): a restore without them
   would leave the profiles' `macro-N` keys with nothing to play.
7. The images (format 2, 2026-11-06): after the last `Save`, each slot
   of the backup whose image hashes differ from the file's gets its
   three sections in one transaction (an absent one is empty, so the
   pad clears it), then a read-back. The pad writes them to its flash
   at `Apply`. A failure here leaves the config saved
   (`FlashState::Images`). A backup with images on a pad with no
   `Cap::GameScreen` is refused before anything is sent.

**All or nothing.** The channel has a transaction, but RAM holds at
most 16 unsaved sections of other slots before a `Save` (the
firmware's overlay). A usual config (the global section, a few profiles
and presets) is **one batch**: one `Apply`, the check, one `Save`. A
failure at any step leaves the flash as it was. A larger config (more
than about 8 profile slots, or many presets) needs more batches, with a
`Save` after each. That is not all or nothing, so the restore refuses
it unless the host allows batches (`--batches`). A failure then says
how many batches the flash holds. A firmware change could make every
restore one batch (a larger overlay, about 0.5 KB of RAM for each
section; or a staged write to the flash that a last request commits);
that waits for the owner.

**A restore that stops.** If the host goes away during a batch, the
pad has not saved it: RAM can hold the new sections (as unsaved
changes), the flash holds the old config. A `Revert`, a restart or a
plug-out brings the old config back.

**Tests.** padii-client: the file against the golden fixture (written by
hand from the CDDL) and the CDDL, a damaged file, another format, the
sections a backup cannot hold, the plan. vpad (`tests/config_backup.rs`,
in the process, no kernel modules): the firmware's channel code with
padii-client: a backup, a factory reset, a restore, the same hash (and
again after `Revert`, from the flash); the clears; another model;
unsaved changes; a restore in two batches; a restore cut off at a
`Put`, at the `Apply` and at the `Save`; the images of a backup back
after a factory reset, and a second restore that clears the images
the backup lacks; the macros of a backup back (a slot written, a slot
removed, a slot skipped), backup, restore, backup gives the same file;
a format 2 file leaves the macros; a pad with no `Cap::Macros` refuses
a file with macros; a cleared slot loses its macros. After a factory reset vpad
now boots its config again from the empty store.

### 8.8 The plan by milestone

| Milestone | Transport |
|---|---|
| M1 | none; the learn identity is read through hidraw |
| M2 | the vendor interface in the PC identities and EP0 (direct reads, console identities) with the M2 message set (§8.10, §8.11); a `picopadii` backend in gamepadii next to the `gp2040` backend |
| M4 | the config backup and restore over the channel (§8.12); the config identity (firmware update) moved to M8 |

### 8.9 The platforms gamepadii runs on

gamepadii is Linux-only today, and the Tauri GUI comes later. Until it
exists, a Windows or macOS user of our firmware can only use the hotkeys
and the OLED menu. A tiny WebUSB page (served from gamepadii.dlu.one,
not from the pad) is the cheapest cross-platform fallback and reuses
`padii-proto` compiled to WebAssembly. Keep it in mind; do not build it
first.
